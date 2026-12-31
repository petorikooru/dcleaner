//! Independent MQTT v5 session task. A failed or timed-out operation is
//! recovered by dropping the entire TLS/TCP/MQTT session and reconnecting.

use crate::ota::{self, Request};
use core::sync::atomic::Ordering;
use core::{
    ffi::CStr,
    num::{NonZeroU16, NonZeroU32},
};
use dcleaning::application::command::{Controller, Outcome, Reason};
use dcleaning::mqtt_fsm::{broker_host, transition, Event, State};
use dcleaning::ota_protocol::{self as ota_protocol, Ack};
use embassy_net::{dns::DnsQueryType, tcp::TcpSocket, Stack};
use embassy_time::{with_timeout, Duration, Instant, Timer};
use heapless::{Deque, Vec};
use mbedtls_rs::{
    AuthMode, Certificate, ClientSessionConfig, Session, SessionConfig, Tls, TlsVersion, X509,
};
use rust_mqtt::{
    buffer::AllocBuffer,
    client::{
        event::Event as MqttEvent,
        options::{
            ConnectOptions, PublicationOptions, RetainHandling, SubscriptionOptions,
            TopicReference, WillOptions,
        },
        Client,
    },
    config::KeepAlive,
    types::{MqttBinary, MqttString, ReasonCode, TopicFilter},
};
use serde::Serialize;
use static_cell::StaticCell;

use crate::{
    config::mqtt as cfg,
    network::{
        tls::{SessionRng, Socket},
        topics::{topic_name, Topics},
    },
    system::supervisor::{Health, MQTT_HEALTH},
};

static RNG: StaticCell<SessionRng> = StaticCell::new();

#[derive(Debug)]
enum Error {
    Dns,
    Tcp,
    Tls,
    MqttConnect,
    KeepAlive,
    Protocol,
    Configuration,
}

fn advance(state: &mut State, event: Event) {
    match transition(*state, event) {
        Some(next) => {
            esp_println::println!("MQTT: {:?} -> {:?}", *state, next);
            *state = next;
        }
        None => {
            esp_println::println!("MQTT invalid transition");
            *state = State::Backoff;
        }
    }
}

#[embassy_executor::task]
pub async fn run(stack: Stack<'static>) {
    MQTT_HEALTH.signal(Health::Starting);
    let (Some(broker), Some(user), Some(password)) = (cfg::BROKER, cfg::USER, cfg::PASSWORD) else {
        esp_println::println!("MQTT disabled: missing configuration");
        MQTT_HEALTH.signal(Health::Degraded);
        return;
    };
    let Some(host) = broker_host(broker) else {
        esp_println::println!("MQTT disabled: invalid broker endpoint");
        MQTT_HEALTH.signal(Health::Degraded);
        return;
    };
    if cfg::CA_DER.is_empty() || user.is_empty() || password.is_empty() {
        esp_println::println!("MQTT disabled: missing trust anchor or credentials");
        MQTT_HEALTH.signal(Health::Degraded);
        return;
    }

    let Some(topics) = Topics::new(cfg::TOPIC, user) else {
        esp_println::println!("MQTT disabled: invalid topic base");
        MQTT_HEALTH.signal(Health::Degraded);
        return;
    };
    // Controller and replay cache live across reconnects, not across reboots.
    let mut controller = Controller::new();

    // Wait for the radio before obtaining cryptographic seed material.
    stack.wait_config_up().await;
    let boot_id = fresh_reboot_nonce();
    let rng = RNG.init(SessionRng::new());
    let tls = match Tls::new(rng) {
        Ok(tls) => tls,
        Err(_) => {
            esp_println::println!("MQTT TLS initialization failed");
            MQTT_HEALTH.signal(Health::Degraded);
            return;
        }
    };

    let mut state = State::WaitingForWifi;
    loop {
        stack.wait_config_up().await;
        if !stack.is_link_up() {
            Timer::after_secs(1).await;
            continue;
        }
        // A committed remote reboot belongs to the flash task, even if this
        // MQTT session disconnects before its acknowledgement.
        if ota::REMOTE_REBOOT_PENDING.load(Ordering::Acquire) {
            Timer::after_millis(100).await;
            continue;
        }
        // Queue reset behind any old flash request, then discard stale replies.
        if ota::REQUEST.try_send(Request::Reset).is_ok() {
            let _ = with_timeout(Duration::from_secs(20), async {
                loop {
                    if ota::RESPONSE.receive().await.event == "OTA_RESET" {
                        break;
                    }
                }
            })
            .await;
        }
        advance(&mut state, Event::NetworkReady);
        if let Err(error) = session(
            stack,
            &tls,
            host,
            user,
            password,
            &topics,
            &mut controller,
            &mut state,
            &boot_id,
        )
        .await
        {
            esp_println::println!("MQTT session ended: {:?}", error);
        }
        crate::navigation::stop();
        crate::actuators::control::stop();
        MQTT_HEALTH.signal(Health::Degraded);
        advance(&mut state, Event::Failed);
        Timer::after_secs(cfg::RETRY_SECS).await;
        advance(&mut state, Event::Retry);
    }
}

async fn session(
    stack: Stack<'static>,
    tls: &Tls<'static>,
    host: &str,
    user: &str,
    password: &str,
    topics: &Topics,
    controller: &mut Controller,
    state: &mut State,
    boot_id: &heapless::String<32>,
) -> Result<(), Error> {
    let timeout = Duration::from_secs(cfg::IO_TIMEOUT_SECS);
    let addresses = with_timeout(timeout, stack.dns_query(host, DnsQueryType::A))
        .await
        .map_err(|_| Error::Dns)?
        .map_err(|_| Error::Dns)?;
    let address = *addresses.first().ok_or(Error::Dns)?;
    let mut rx = [0; cfg::TCP_BUFFER];
    let mut tx = [0; cfg::TCP_BUFFER];
    let mut tcp = TcpSocket::new(stack, &mut rx, &mut tx);
    with_timeout(timeout, tcp.connect((address, cfg::PORT)))
        .await
        .map_err(|_| Error::Tcp)?
        .map_err(|_| Error::Tcp)?;

    let mut name = [0u8; 254];
    name[..host.len()].copy_from_slice(host.as_bytes());
    let name =
        CStr::from_bytes_with_nul(&name[..host.len() + 1]).map_err(|_| Error::Configuration)?;
    let ca = Certificate::new(X509::DER(cfg::CA_DER)).map_err(|_| Error::Tls)?;
    let mut config = ClientSessionConfig::new();
    config.ca_chain = Some(ca);
    config.server_name = Some(name);
    config.auth_mode = AuthMode::Required;
    config.min_version = TlsVersion::Tls1_2;
    let config = SessionConfig::Client(config);
    let transport = Session::new(tls.reference(), Socket(tcp), &config).map_err(|_| Error::Tls)?;

    let username = MqttString::from_str(user).map_err(|_| Error::Configuration)?;
    let password = MqttBinary::from_slice(password.as_bytes()).map_err(|_| Error::Configuration)?;
    let keep_alive = NonZeroU16::new(cfg::KEEP_ALIVE_SECS).ok_or(Error::Configuration)?;
    let limit = NonZeroU32::new(cfg::MAX_PACKET).ok_or(Error::Configuration)?;
    let will = WillOptions::new(
        topic_name(&topics.availability).ok_or(Error::Configuration)?,
        MqttBinary::from_slice(br#"{"online":false}"#).map_err(|_| Error::Configuration)?,
    )
    .at_least_once()
    .retain()
    .payload_format_indicator(true);
    let options = ConnectOptions::new()
        .will(will)
        .clean_start()
        .keep_alive(KeepAlive::Seconds(keep_alive))
        .maximum_packet_size(limit)
        .user_name(username)
        .password(password);

    // A unique client ID from the network interface MAC, with no secret data.
    let mac = esp_radio::wifi::sta_mac();
    let mut id = [0u8; 16];
    id[..4].copy_from_slice(b"esp-");
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for (i, byte) in mac.iter().copied().enumerate() {
        id[4 + 2 * i] = HEX[usize::from(byte >> 4)];
        id[5 + 2 * i] = HEX[usize::from(byte & 0x0f)];
    }
    let id = core::str::from_utf8(&id).map_err(|_| Error::Configuration)?;
    let id = MqttString::from_str(id).map_err(|_| Error::Configuration)?;

    let mut buffer = AllocBuffer;
    let mut client: Client<'_, '_, _, _, 1, 1, 1, 0, 4, 0, 0> = Client::new(&mut buffer);
    // Session write performs TLS handshake before transmitting MQTT credentials.
    let _ = with_timeout(timeout, client.connect(transport, &options, Some(id)))
        .await
        .map_err(|_| Error::MqttConnect)?
        .map_err(|_| Error::MqttConnect)?;

    // Suppress retained replay, and preserve the retain bit on live messages.
    let filter =
        TopicFilter::new(MqttString::from_str(&topics.cmd).map_err(|_| Error::Configuration)?)
            .ok_or(Error::Configuration)?;
    let mut subscription = SubscriptionOptions::new().at_least_once();
    subscription.retain_handling = RetainHandling::NeverSend;
    subscription.retain_as_published = true;
    let sub_id = with_timeout(timeout, client.subscribe(filter, &subscription))
        .await
        .map_err(|_| Error::Protocol)?
        .map_err(|_| Error::Protocol)?;
    match with_timeout(timeout, client.poll()).await {
        Ok(Ok(MqttEvent::Suback(ack)))
            if ack.packet_identifier == sub_id && ack.reason_code == ReasonCode::GrantedQoS1 => {}
        _ => return Err(Error::Protocol),
    }

    let ota_filter = TopicFilter::new(
        MqttString::from_str(&topics.ota_chunk).map_err(|_| Error::Configuration)?,
    )
    .ok_or(Error::Configuration)?;
    let ota_sub = with_timeout(timeout, client.subscribe(ota_filter, &subscription))
        .await
        .map_err(|_| Error::Protocol)?
        .map_err(|_| Error::Protocol)?;
    match with_timeout(timeout, client.poll()).await {
        Ok(Ok(MqttEvent::Suback(ack)))
            if ack.packet_identifier == ota_sub && ack.reason_code == ReasonCode::GrantedQoS1 => {}
        _ => return Err(Error::Protocol),
    }

    let period = match client.shared_config().keep_alive {
        KeepAlive::Infinite => Duration::from_secs(15),
        KeepAlive::Seconds(secs) => Duration::from_millis(u64::from(secs.get()) * 500),
    };
    let mut next_ping = Instant::now() + period;
    let mut ping_deadline = None;
    let mut next_status = Instant::now();
    let mut next_telemetry = Instant::now();
    let mut availability = true;
    let mut pending = None;
    let mut ready = false;
    let mut events = Deque::<Outcome, 8>::new();
    let mut manual = crate::actuators::manual::Controller::new();
    let mut manual_events = Deque::<crate::actuators::manual::Reply, 4>::new();
    let mut ota_reply: Option<Ack> = None;
    let mut reboot_reply: Option<RemoteRebootReply> = None;
    let mut reboot_challenge: Option<(heapless::String<32>, Instant)> = None;
    // Added capability and health metadata; bounded buffer, still well below MAX_PACKET.
    let mut payload = [0u8; 2048];

    loop {
        let now = Instant::now();
        if !stack.is_link_up() || !stack.is_config_up() {
            return Err(Error::Tcp);
        }
        if pending
            .as_ref()
            .is_some_and(|(_, deadline, _, _, _)| now >= *deadline)
            || ping_deadline.is_some_and(|deadline| now >= deadline)
        {
            return Err(Error::KeepAlive);
        }

        // At most one outgoing QoS1 packet in flight.
        if pending.is_none() {
            let outgoing = if availability {
                availability = false;
                Some((
                    &topics.availability,
                    true,
                    true,
                    true,
                    false,
                    copy_payload(&mut payload, br#"{"online":true}"#)?,
                ))
            } else if ready && reboot_reply.is_some() {
                let reply = reboot_reply.take().ok_or(Error::Protocol)?;
                let reboot = reply.event == "REBOOT_ACCEPTED";
                Some((
                    &topics.event,
                    true,
                    false,
                    false,
                    reboot,
                    encode(&mut payload, &reply)?,
                ))
            } else if ready && ota_reply.is_some() {
                let reply = ota_reply.take().ok_or(Error::Protocol)?;
                let reboot = reply.event == "OTA_REBOOTING";
                esp_println::println!("OTA: {} offset={}", reply.event, reply.next_offset);
                Some((
                    &topics.ota_ack,
                    true,
                    false,
                    false,
                    reboot,
                    encode(&mut payload, &reply)?,
                ))
            } else if ready && !manual_events.is_empty() {
                // Challenge/renewal events are time-sensitive. Do not let an
                // immediate status refresh delay every token acknowledgement.
                let event = manual_events.pop_front().ok_or(Error::Protocol)?;
                Some((
                    &topics.event,
                    true,
                    false,
                    false,
                    false,
                    encode(&mut payload, &event)?,
                ))
            } else if ready && now >= next_status {
                next_status = now
                    + Duration::from_secs(
                        if crate::navigation::active() || crate::actuators::control::drive_active()
                        {
                            1
                        } else {
                            cfg::STATUS_INTERVAL_SECS
                        },
                    );
                let (state_name, reason) = robot_state(controller);
                Some((
                    &topics.status,
                    true,
                    true,
                    false,
                    false,
                    encode(
                        &mut payload,
                        &Status {
                            state: state_name,
                            reason,
                            firmware_version: env!("CARGO_PKG_VERSION"),
                            ota_ready: ota::READY.load(Ordering::Acquire),
                            actuator: crate::actuators::control::snapshot(),
                            navigation: crate::navigation::snapshot(),
                            lift: crate::lift::snapshot(),
                            uptime_ms: Instant::now().as_millis(),
                            boot_id: (*boot_id).clone(),
                            capabilities: Capabilities::current(),
                        },
                    )?,
                ))
            } else if ready {
                if let Some(event) = events.pop_front() {
                    Some((
                        &topics.event,
                        true,
                        false,
                        false,
                        false,
                        encode(&mut payload, &event)?,
                    ))
                } else if now >= next_telemetry {
                    next_telemetry = now + Duration::from_secs(cfg::TELEMETRY_INTERVAL_SECS);
                    let sensors = crate::sensors::snapshot();
                    Some((
                        &topics.telemetry,
                        false,
                        false,
                        false,
                        false,
                        encode(
                            &mut payload,
                            &Telemetry {
                                device_id: user,
                                state: robot_state(controller).0,
                                distance_mm: sensors.distance_mm,
                                yaw_deg: sensors.yaw_deg,
                                battery_v: sensors.battery_v,
                                accel_mps2: sensors.accel_mps2,
                                gyro_dps: sensors.gyro_dps,
                                temperature_c: sensors.temperature_c,
                                pressure_hpa: sensors.pressure_hpa,
                                uptime_ms: Instant::now().as_millis(),
                                heading_valid: sensors.yaw_deg.is_some_and(f32::is_finite),
                                sensor_health: crate::sensors::remote_health(),
                            },
                        )?,
                    ))
                } else {
                    None
                }
            } else {
                None
            };

            if let Some((topic, qos1, retain, online_message, reboot, length)) = outgoing {
                let name = topic_name(topic).ok_or(Error::Configuration)?;
                let mut options = PublicationOptions::new(TopicReference::Name(name))
                    .payload_format_indicator(true);
                if qos1 {
                    options = options.at_least_once();
                }
                if retain {
                    options = options.retain();
                }
                let id = with_timeout(
                    timeout,
                    client.publish(&options, (&payload[..length]).into()),
                )
                .await
                .map_err(|_| Error::Protocol)?
                .map_err(|_| Error::Protocol)?;
                if qos1 {
                    let remote_reboot = reboot && topic == &topics.event;
                    pending = Some((
                        id.ok_or(Error::Protocol)?,
                        Instant::now() + timeout,
                        online_message,
                        reboot,
                        remote_reboot,
                    ));
                }
                next_ping = Instant::now() + period;
            }
        }

        if ping_deadline.is_none() && Instant::now() >= next_ping {
            with_timeout(timeout, client.ping())
                .await
                .map_err(|_| Error::KeepAlive)?
                .map_err(|_| Error::KeepAlive)?;
            ping_deadline = Some(Instant::now() + timeout);
            next_ping = Instant::now() + period;
        }

        // The header read is cancel-safe; the body read is not. If body I/O
        // times out, abandon this session instead of resuming a partial packet.
        let header = match with_timeout(Duration::from_millis(100), client.poll_header()).await {
            Ok(Ok(header)) => header,
            Ok(Err(_)) => return Err(Error::Protocol),
            Err(_) => continue,
        };
        match with_timeout(timeout, client.poll_body(header)).await {
            Ok(Ok(MqttEvent::Pingresp)) => {
                ping_deadline = None;
                crate::navigation::heartbeat();
            }
            Ok(Ok(MqttEvent::PublishAcknowledged(ack))) => {
                if let Some((id, _, online_message, reboot, remote_reboot)) = pending {
                    if id == ack.packet_identifier {
                        pending = None;
                        crate::navigation::heartbeat();
                        if remote_reboot {
                            if ota::REMOTE_REBOOT_PENDING.load(Ordering::Acquire) {
                                ota::REMOTE_REBOOT_ACK.signal(());
                            }
                        } else if reboot {
                            ota::REBOOT_ACK.signal(());
                        }
                        if online_message {
                            ready = true;
                            advance(state, Event::Connected);
                            MQTT_HEALTH.signal(Health::Operational);
                            esp_println::println!("MQTT v5 connected; command subscription ready");
                        }
                    }
                }
            }
            Ok(Ok(MqttEvent::PublishRejected(_))) => return Err(Error::Protocol),
            Ok(Ok(MqttEvent::Publish(message))) => {
                crate::navigation::heartbeat();
                if !message.retain && !ota::REMOTE_REBOOT_PENDING.load(Ordering::Acquire) {
                    if let Some(name) = message.topic.name() {
                        let topic: &MqttString<'_> = name.as_ref();
                        if topic.as_str() == topics.cmd.as_str() {
                            let bytes: &[u8] = message.message.as_ref();
                            let parsed =
                                serde_json_core::from_slice::<ota_protocol::Command<'_>>(bytes)
                                    .ok();
                            if ready
                                && bytes.len() <= 512
                                && parsed.as_ref().is_some_and(|(cmd, _)| {
                                    matches!(cmd.command, "REBOOT_PREPARE" | "REBOOT")
                                })
                            {
                                if let Some((cmd, used)) = parsed.as_ref() {
                                    if ota_protocol::valid_id(cmd.command_id)
                                        && bytes[*used..].iter().all(|b| b.is_ascii_whitespace())
                                        && reboot_reply.is_none()
                                    {
                                        let mut id = heapless::String::<48>::new();
                                        id.push_str(cmd.command_id).map_err(|_| Error::Protocol)?;
                                        let mut reply = RemoteRebootReply {
                                            event: "REBOOT_REJECTED",
                                            command_id: id,
                                            reason: "NOT_IDLE_OR_OTA_BUSY",
                                            nonce: None,
                                            boot_id: (*boot_id).clone(),
                                        };
                                        if cmd.command == "REBOOT_PREPARE" {
                                            reboot_challenge = None;
                                            if ota::remote_reboot_idle() && ota_reply.is_none() {
                                                let nonce = fresh_reboot_nonce();
                                                reboot_challenge = Some((
                                                    nonce.clone(),
                                                    Instant::now() + Duration::from_secs(10),
                                                ));
                                                reply.event = "REBOOT_CHALLENGE";
                                                reply.reason = "READY";
                                                reply.nonce = Some(nonce);
                                            }
                                        } else {
                                            // Consume the challenge even on failure; a duplicate
                                            // execute cannot reboot the next boot or MQTT session.
                                            let valid = reboot_challenge.take().is_some_and(
                                                |(nonce, deadline)| {
                                                    cmd.nonce == Some(nonce.as_str())
                                                        && Instant::now() < deadline
                                                },
                                            );
                                            if !valid {
                                                reply.reason = "INVALID_OR_EXPIRED_CHALLENGE";
                                            } else if ota::remote_reboot_idle()
                                                && ota_reply.is_none()
                                            {
                                                let response = ota_exchange(Request::RemoteReboot(
                                                    reply.command_id.clone(),
                                                    Instant::now() + Duration::from_secs(3),
                                                ))
                                                .await?;
                                                reply.event = response.event;
                                                reply.reason = response.reason.unwrap_or("UNKNOWN");
                                            }
                                        }
                                        reboot_reply = Some(reply);
                                    }
                                }
                            } else if ready
                                && bytes.len() <= 512
                                && parsed.as_ref().is_some_and(|(cmd, _)| {
                                    matches!(cmd.command, "OTA_PREPARE" | "OTA_UPDATE")
                                })
                            {
                                reboot_challenge = None;
                                if ota_reply.is_some() {
                                    return Err(Error::Protocol);
                                }
                                manual.block();
                                manual_events.clear();
                                with_timeout(Duration::from_secs(1), async {
                                    while !crate::actuators::control::outputs_disabled() {
                                        Timer::after_millis(10).await;
                                    }
                                })
                                .await
                                .map_err(|_| Error::Protocol)?;
                                Timer::after_millis(crate::config::actuators::BETWEEN_RUNS_MS)
                                    .await;
                                let mut nonce = [0; 16];
                                for part in nonce.chunks_exact_mut(4) {
                                    part.copy_from_slice(
                                        &esp_hal::rng::Rng::new().random().to_le_bytes(),
                                    );
                                }
                                let data = Vec::from_slice(bytes).map_err(|_| Error::Protocol)?;
                                ota_reply = Some(
                                    ota_exchange(Request::Command {
                                        base: topics.base.clone(),
                                        bytes: data,
                                        nonce,
                                    })
                                    .await?,
                                );
                            } else {
                                // A different control command invalidates an outstanding reboot challenge.
                                reboot_challenge = None;
                                let manual_reply =
                                    if ready && bytes.len() <= 512 && manual_events.len() < 4 {
                                        manual.handle(bytes)
                                    } else {
                                        None
                                    };
                                if let Some(reply) = manual_reply {
                                    if manual_events.push_back(reply).is_err() {
                                        manual.stop();
                                        return Err(Error::Protocol);
                                    }
                                } else {
                                    let outcome = controller.handle(bytes, None);
                                    if outcome.event == "COMMAND_ACCEPTED" {
                                        manual.stop();
                                        manual_events.clear();
                                        // STOP cancels a transfer before its commit point.
                                        let _ = ota::REQUEST.try_send(Request::Stop);
                                    }
                                    if events.push_back(outcome).is_err() {
                                        esp_println::println!(
                                            "MQTT event queue full; acknowledgement dropped"
                                        );
                                    }
                                }
                            }
                            // Repeated manual renewals must not starve telemetry.
                            if !parsed
                                .as_ref()
                                .is_some_and(|(cmd, _)| cmd.command == "MANUAL_RENEW")
                            {
                                next_status = Instant::now();
                            }
                        } else if ready && topic.as_str() == topics.ota_chunk.as_str() {
                            // The host waits at each window boundary. If a rejection
                            // is queued, discard already-in-flight packets until it is sent.
                            if ota_reply.is_none() {
                                let bytes = Vec::from_slice(message.message.as_ref())
                                    .map_err(|_| Error::Protocol)?;
                                let reply = ota_exchange(Request::Chunk(bytes)).await?;
                                if reply.event != "OTA_CHUNK_BUFFERED" {
                                    ota_reply = Some(reply);
                                }
                            }
                        }
                    }
                }
            }
            Ok(Ok(_)) => {}
            _ => return Err(Error::Protocol),
        }
    }
}

fn fresh_reboot_nonce() -> heapless::String<32> {
    let mut random = [0u8; 16];
    for part in random.chunks_exact_mut(4) {
        part.copy_from_slice(&esp_hal::rng::Rng::new().random().to_le_bytes());
    }
    ota_protocol::nonce_hex(&random)
}

#[derive(Serialize)]
struct RemoteRebootReply {
    event: &'static str,
    command_id: heapless::String<48>,
    reason: &'static str,
    nonce: Option<heapless::String<32>>,
    boot_id: heapless::String<32>,
}

fn robot_state(controller: &Controller) -> (&'static str, Reason) {
    if crate::navigation::operator_paused() {
        ("PAUSED", Reason::OperatorPause)
    } else if crate::navigation::paused() {
        ("PAUSED", Reason::PickupInterlock)
    } else if crate::navigation::active() {
        ("CLEANING", Reason::SupervisedTest)
    } else if crate::actuators::control::drive_active() {
        ("MANUAL", Reason::ManualDrive)
    } else {
        (controller.state(), controller.reason())
    }
}

#[derive(Serialize)]
struct Capabilities {
    protocol_revision: u8,
    remote_reboot: bool,
    supervised_cleaning: bool,
    operator_pause: bool,
    manual_drive: bool,
    manual_reverse: bool,
    manual_turns: bool,
    manual_max_duty: u8,
    manual_lease_ms: u16,
    bench_tests: bool,
    sensor_health: bool,
    relative_heading: bool,
    manual_ready: bool,
    cleaning_ready: bool,
    resume_ready: bool,
    position_odometry: bool,
    readiness_check: bool,
}
impl Capabilities {
    fn current() -> Self {
        use crate::config::{actuators as a, drive as d, navigation as n};
        Self {
            protocol_revision: 2,
            remote_reboot: true,
            supervised_cleaning: n::ENABLED && crate::config::sensors::imu(),
            operator_pause: n::ENABLED,
            manual_drive: d::ENABLED,
            manual_reverse: d::ENABLED && d::ALLOW_REVERSE,
            manual_turns: d::ENABLED && d::ALLOW_TURNS,
            manual_max_duty: d::MAX_DUTY,
            manual_lease_ms: d::LEASE_MS,
            bench_tests: a::BENCH_ENABLED,
            sensor_health: true,
            relative_heading: crate::config::sensors::imu(),
            position_odometry: false,
            readiness_check: true,
            manual_ready: crate::actuators::control::drive_ready(),
            cleaning_ready: crate::navigation::ready(),
            resume_ready: crate::navigation::resume_ready(),
        }
    }
}

#[derive(Serialize)]
struct Status {
    boot_id: heapless::String<32>,
    state: &'static str,
    reason: Reason,
    firmware_version: &'static str,
    ota_ready: bool,
    actuator: crate::actuators::control::Snapshot,
    navigation: crate::navigation::Snapshot,
    lift: crate::lift::Snapshot,
    uptime_ms: u64,
    capabilities: Capabilities,
}

#[derive(Serialize)]
struct Telemetry<'a> {
    device_id: &'a str,
    state: &'static str,
    distance_mm: Option<u32>,
    yaw_deg: Option<f32>,
    battery_v: Option<f32>,
    accel_mps2: Option<[f32; 3]>,
    gyro_dps: Option<[f32; 3]>,
    temperature_c: Option<f32>,
    pressure_hpa: Option<f32>,
    uptime_ms: u64,
    heading_valid: bool,
    sensor_health: crate::sensors::RemoteHealth,
}

fn encode<T: Serialize>(buf: &mut [u8], value: &T) -> Result<usize, Error> {
    serde_json_core::to_slice(value, buf).map_err(|_| Error::Protocol)
}

fn copy_payload(buf: &mut [u8], value: &[u8]) -> Result<usize, Error> {
    buf.get_mut(..value.len())
        .ok_or(Error::Protocol)?
        .copy_from_slice(value);
    Ok(value.len())
}

async fn ota_exchange(request: Request) -> Result<Ack, Error> {
    // The flash task owns all flash I/O. Only one request is outstanding.
    with_timeout(Duration::from_secs(20), ota::REQUEST.send(request))
        .await
        .map_err(|_| Error::Protocol)?;
    with_timeout(Duration::from_secs(20), ota::RESPONSE.receive())
        .await
        .map_err(|_| Error::Protocol)
}
