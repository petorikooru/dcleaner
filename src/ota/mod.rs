//! OTA task: receives bounded MQTT messages, validates signatures, owns flash,
//! writes the inactive slot, checks read-back SHA-256, then schedules reboot.
mod flash;

use core::sync::atomic::{AtomicBool, Ordering};
use dcleaning::ota_protocol::{self as protocol, Ack, Manifest, State, CHUNK, HEADER};
use embassy_futures::select::{select, Either};
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel, signal::Signal,
};
use embassy_time::{with_timeout, Duration, Instant, Timer};
use esp_storage::FlashStorage;
use heapless::{String, Vec};
pub static READY: AtomicBool = AtomicBool::new(false);
/// LED notification only; does not affect OTA authorization.
pub static INDICATOR_ACTIVE: AtomicBool = AtomicBool::new(false);
pub static INDICATOR_FAULT: AtomicBool = AtomicBool::new(false);
/// Prevent other MQTT commands while a remote reset is committed.
pub static REMOTE_REBOOT_PENDING: AtomicBool = AtomicBool::new(false);

pub fn remote_reboot_idle() -> bool {
    !REMOTE_REBOOT_PENDING.load(Ordering::Acquire)
        && !INDICATOR_ACTIVE.load(Ordering::Acquire)
        && !crate::network::provision::ACTIVE.load(Ordering::Acquire)
        && !crate::navigation::active()
        && !crate::actuators::control::faulted()
        && crate::actuators::control::outputs_disabled()
}

pub enum Request {
    Command {
        base: String<160>,
        bytes: Vec<u8, 512>,
        nonce: [u8; 16],
    },
    Chunk(Vec<u8, { CHUNK + HEADER }>),
    Reset,
    Stop,
    RemoteReboot(String<48>, Instant),
    WifiSave(dcleaning::wifi_credentials::Record),
}
pub static REQUEST: Channel<CriticalSectionRawMutex, Request, 2> = Channel::new();
pub static RESPONSE: Channel<CriticalSectionRawMutex, Ack, 2> = Channel::new();
/// Separate signal prevents startup health from being dropped by a full MQTT request queue.
pub static SYSTEM_HEALTHY: Signal<CriticalSectionRawMutex, ()> = Signal::new();
pub static REBOOT_ACK: Signal<CriticalSectionRawMutex, ()> = Signal::new();
pub static REMOTE_REBOOT_ACK: Signal<CriticalSectionRawMutex, ()> = Signal::new();

fn ack(event: &'static str, id: &str, offset: u32, reason: Option<&'static str>) -> Ack {
    let mut command_id = String::new();
    if protocol::valid_id(id) {
        let _ = command_id.push_str(id);
    }
    Ack {
        event,
        command_id,
        next_offset: offset,
        nonce: None,
        reason,
        version: env!("CARGO_PKG_VERSION"),
        chunk_bytes: None,
        window: None,
    }
}

struct Transfer {
    state: State,
    id: String<48>,
    nonce: [u8; 16],
    manifest: Option<Manifest>,
    offset: u32,
    chunk_bytes: u32,
    window: u32,
    deadline: Instant,
}
impl Transfer {
    fn new() -> Self {
        Self {
            state: State::Idle,
            id: String::new(),
            nonce: [0; 16],
            manifest: None,
            offset: 0,
            chunk_bytes: protocol::LEGACY_CHUNK as u32,
            window: 1,
            deadline: Instant::now(),
        }
    }
    fn reset(&mut self) {
        *self = Self::new();
        INDICATOR_ACTIVE.store(false, Ordering::Release);
    }
    fn reject(&self, why: &'static str) -> Ack {
        ack("OTA_REJECTED", &self.id, self.offset, Some(why))
    }
}

#[embassy_executor::task]
pub async fn run(mut storage: FlashStorage<'static>) {
    let inspected = flash::inspect(&mut storage);
    let flash_error = inspected.as_ref().err().map(flash::Error::reason);
    let target = inspected.ok();
    let key = option_env!("OTA_PUBLIC_KEY")
        .and_then(protocol::hex::<32>)
        .filter(|key| ed25519_dalek::VerifyingKey::from_bytes(key).is_ok());
    let current = protocol::version(env!("CARGO_PKG_VERSION"));
    esp_println::println!(
        "OTA startup: signing key configured={}, version={}, flash={}",
        key.is_some(),
        env!("CARGO_PKG_VERSION"),
        flash_error.unwrap_or("OK")
    );
    if let Some(target) = &target {
        esp_println::println!(
            "OTA: running slot={}, awaiting confirmation={}",
            target.running,
            target.unconfirmed
        );
    }
    let mut confirmation_error = None;
    let mut transfer = Transfer::new();
    let mut healthy = false;
    let boot_deadline = Instant::now() + Duration::from_secs(90);
    let gesture_deadline = Instant::now() + Duration::from_secs(6);
    let mut gesture_cleared = false;
    loop {
        if !gesture_cleared && Instant::now() >= gesture_deadline {
            crate::network::provision::storage::clear_gesture(&mut storage);
            gesture_cleared = true;
        }
        if !healthy
            && target.as_ref().is_some_and(|target| target.unconfirmed)
            && Instant::now() >= boot_deadline
        {
            if let Some(target) = &target {
                if flash::reject_boot(&mut storage, target).is_ok() {
                    esp_hal::system::software_reset();
                }
            }
        }
        let request = match with_timeout(
            Duration::from_secs(1),
            select(SYSTEM_HEALTHY.wait(), REQUEST.receive()),
        )
        .await
        {
            Ok(Either::Second(value)) => value,
            Ok(Either::First(())) => {
                if let Some(target) = &target {
                    match flash::confirm(&mut storage, target) {
                        Ok(()) => {
                            healthy = true;
                            confirmation_error = None;
                        }
                        Err(error) => {
                            healthy = false;
                            confirmation_error = Some(error.reason());
                        }
                    }
                }
                let ready = healthy && key.is_some() && current.is_some();
                READY.store(ready, Ordering::Release);
                esp_println::println!(
                    "OTA: system healthy signal, ready={}, confirmation={}",
                    ready,
                    confirmation_error.unwrap_or(if healthy { "OK" } else { "NO_VALID_TARGET" })
                );
                continue;
            }
            Err(_) => {
                if transfer.state != State::Idle && Instant::now() >= transfer.deadline {
                    transfer.reset();
                }
                continue;
            }
        };
        if transfer.state != State::Idle && Instant::now() >= transfer.deadline {
            transfer.reset();
        }
        let result = match request {
            Request::RemoteReboot(id, deadline) => {
                // This task owns flash. Never reset a challenged/in-flight OTA,
                // an unconfirmed boot, a startup provisioning gesture or a live actuator.
                if Instant::now() >= deadline
                    || transfer.state != State::Idle
                    || !gesture_cleared
                    || (!healthy && target.as_ref().is_some_and(|target| target.unconfirmed))
                    || !remote_reboot_idle()
                {
                    ack("REBOOT_REJECTED", &id, 0, Some("NOT_IDLE_OR_OTA_BUSY"))
                } else {
                    REMOTE_REBOOT_ACK.reset();
                    REMOTE_REBOOT_PENDING.store(true, Ordering::Release);
                    RESPONSE
                        .send(ack("REBOOT_ACCEPTED", &id, 0, Some("REBOOT_PENDING")))
                        .await;
                    // Independent bounded PUBACK signal. The flash
                    // task remains exclusive until reset (or final safety rejection).
                    let _ = with_timeout(Duration::from_secs(5), REMOTE_REBOOT_ACK.wait()).await;
                    Timer::after_millis(100).await;
                    if !crate::network::provision::ACTIVE.load(Ordering::Acquire)
                        && !crate::navigation::active()
                        && !crate::actuators::control::faulted()
                        && crate::actuators::control::outputs_disabled()
                    {
                        esp_hal::system::software_reset();
                    }
                    REMOTE_REBOOT_PENDING.store(false, Ordering::Release);
                    continue;
                }
            }
            Request::WifiSave(record) => {
                let saved = transfer.state == State::Idle
                    && crate::network::provision::storage::save(&mut storage, record).is_ok();
                crate::network::provision::SAVE_RESULT.signal(saved);
                continue;
            }
            Request::Reset => {
                transfer.reset();
                RESPONSE.send(ack("OTA_RESET", "", 0, None)).await;
                continue;
            }
            Request::Stop => {
                transfer.reset();
                continue;
            }
            Request::Command { base, bytes, nonce } => {
                let Ok((cmd, used)) = serde_json_core::from_slice::<protocol::Command<'_>>(&bytes)
                else {
                    RESPONSE
                        .send(ack("OTA_REJECTED", "", 0, Some("INVALID_COMMAND")))
                        .await;
                    continue;
                };
                if !protocol::valid_id(cmd.command_id)
                    || bytes[used..].iter().any(|b| !b.is_ascii_whitespace())
                {
                    ack("OTA_REJECTED", "", 0, Some("INVALID_COMMAND"))
                } else if let Some(reason) = if key.is_none() {
                    Some("OTA_PUBLIC_KEY_MISSING_OR_INVALID")
                } else if let Some(reason) = flash_error {
                    Some(reason)
                } else if current.is_none() {
                    Some("OTA_INVALID_RUNNING_VERSION")
                } else if !healthy {
                    Some(confirmation_error.unwrap_or("OTA_SYSTEM_NOT_HEALTHY"))
                } else {
                    None
                } {
                    ack("OTA_REJECTED", cmd.command_id, 0, Some(reason))
                } else if crate::navigation::active()
                    || !crate::actuators::control::outputs_disabled()
                {
                    ack(
                        "OTA_REJECTED",
                        cmd.command_id,
                        0,
                        Some("ACTUATOR_OUTPUTS_NOT_DISABLED"),
                    )
                } else if cmd.command == "OTA_PREPARE" && transfer.state != State::Receiving {
                    transfer.reset();
                    let _ = transfer.id.push_str(cmd.command_id);
                    transfer.nonce = nonce;
                    transfer.state = State::Challenged;
                    transfer.deadline =
                        Instant::now() + Duration::from_secs(protocol::TIMEOUT_SECS);
                    let mut response = ack("OTA_CHALLENGE", &transfer.id, 0, None);
                    response.nonce = Some(protocol::nonce_hex(&nonce));
                    response.chunk_bytes = Some(CHUNK as u32);
                    response.window = Some(protocol::WINDOW);
                    response
                } else if cmd.command == "OTA_UPDATE"
                    && transfer.state == State::Challenged
                    && cmd.command_id == transfer.id.as_str()
                    && Instant::now() < transfer.deadline
                {
                    // Single-use challenge; a failed signature also consumes it.
                    transfer.state = State::Idle;
                    let manifest = match (key, current) {
                        (Some(key), Some(current)) => {
                            protocol::verify(&cmd, &base, transfer.nonce, &key, current)
                        }
                        _ => None,
                    };
                    if let (Some(manifest), Some((chunk_bytes, window))) =
                        (manifest, protocol::transport(cmd.chunk_bytes, cmd.window))
                    {
                        transfer.chunk_bytes = chunk_bytes;
                        transfer.window = window;
                        transfer.manifest = Some(manifest);
                        transfer.state = State::Receiving;
                        INDICATOR_FAULT.store(false, Ordering::Release);
                        INDICATOR_ACTIVE.store(true, Ordering::Release);
                        transfer.offset = 0;
                        transfer.deadline =
                            Instant::now() + Duration::from_secs(protocol::TIMEOUT_SECS);
                        ack("OTA_STARTED", &transfer.id, 0, None)
                    } else {
                        transfer.reject("SIGNATURE_OR_MANIFEST_INVALID")
                    }
                } else {
                    ack(
                        "OTA_REJECTED",
                        cmd.command_id,
                        0,
                        Some("INVALID_STATE_OR_CHALLENGE"),
                    )
                }
            }
            Request::Chunk(bytes) => {
                let result =
                    receive_chunk(&mut storage, target.as_ref(), &mut transfer, &bytes).await;
                if transfer.state == State::ReadyToReboot {
                    RESPONSE.send(result).await;
                    // Give the MQTT task a bounded opportunity to send the final acknowledgment.
                    let _ = with_timeout(Duration::from_secs(10), REBOOT_ACK.wait()).await;
                    Timer::after_millis(100).await;
                    esp_hal::system::software_reset();
                }
                result
            }
        };
        RESPONSE.send(result).await;
    }
}

async fn receive_chunk(
    storage: &mut FlashStorage<'_>,
    target: Option<&flash::Target>,
    t: &mut Transfer,
    packet: &[u8],
) -> Ack {
    let (Some(target), Some(manifest), Some((nonce, offset, data))) =
        (target, t.manifest, protocol::chunk(packet))
    else {
        return t.reject("INVALID_CHUNK");
    };
    if t.state != State::Receiving || Instant::now() >= t.deadline || nonce != manifest.nonce {
        return t.reject("NO_ACTIVE_TRANSFER");
    }
    let expected_size = (manifest.size - t.offset).min(t.chunk_bytes) as usize;
    if offset < t.offset {
        // QoS1 redelivery never erases or rewrites any already committed sector.
        if offset % t.chunk_bytes != 0
            || offset
                .checked_add(data.len() as u32)
                .is_none_or(|end| end > t.offset)
            || data.len() != (manifest.size - offset).min(t.chunk_bytes) as usize
        {
            return t.reject("INVALID_DUPLICATE_CHUNK");
        }
        return ack(
            if protocol::ack_due(t.offset, manifest.size, t.chunk_bytes, t.window) {
                "OTA_CHUNK_WRITTEN"
            } else {
                "OTA_CHUNK_BUFFERED"
            },
            &t.id,
            t.offset,
            None,
        );
    }
    if offset != t.offset || data.len() != expected_size {
        return t.reject("INVALID_OFFSET_OR_LENGTH");
    }
    if offset == 0 && !protocol::image_header(data, manifest.version) {
        let result = t.reject("INVALID_IMAGE_HEADER");
        t.reset();
        return result;
    }
    if let Err(error) = flash::write_chunk(storage, target, offset, data) {
        esp_println::println!("OTA flash failure: {:?}", error);
        INDICATOR_FAULT.store(true, Ordering::Release);
        let result = t.reject("FLASH_WRITE_FAILED");
        t.reset();
        return result;
    }
    t.offset += data.len() as u32;
    t.deadline = Instant::now() + Duration::from_secs(protocol::TIMEOUT_SECS);
    if t.offset != manifest.size {
        // Internal response lets MQTT continue; broker receives a cumulative
        // application acknowledgement only at a complete window boundary.
        let event = if protocol::ack_due(t.offset, manifest.size, t.chunk_bytes, t.window) {
            "OTA_CHUNK_WRITTEN"
        } else {
            "OTA_CHUNK_BUFFERED"
        };
        return ack(event, &t.id, t.offset, None);
    }
    t.state = State::Verifying;
    if flash::verify(storage, target, manifest.size, manifest.digest)
        .await
        .is_err()
        || flash::activate(storage, target).is_err()
    {
        INDICATOR_FAULT.store(true, Ordering::Release);
        let result = t.reject("VERIFY_OR_ACTIVATION_FAILED");
        t.reset();
        return result;
    }
    t.state = State::ReadyToReboot;
    ack("OTA_REBOOTING", &t.id, t.offset, None)
}
