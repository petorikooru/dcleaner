//! WPA2 station lifecycle and DHCP. The Wi-Fi task owns the controller;
//! the runner owns the station interface and handles packets independently.

use super::provision;
use dcleaning::{
    wifi_credentials::{Credentials, Record},
    wifi_fsm::{transition, WifiEvent, WifiState},
};
use embassy_executor::Spawner;
use embassy_net::{Runner, Stack, StackResources};
use embassy_time::{with_timeout, Duration, Instant, Timer};
use esp_hal::{peripherals::WIFI, rng::Rng};
use esp_radio::{
    wifi::{AuthMethod, ClientConfig, Config, ModeConfig, WifiController, WifiDevice},
    Controller,
};
use static_cell::StaticCell;

use crate::{
    config::network as cfg,
    system::supervisor::{Health, WIFI_HEALTH},
};

static RADIO: StaticCell<Controller<'static>> = StaticCell::new();
pub(super) static RESOURCES: StaticCell<StackResources<{ cfg::SOCKET_COUNT }>> = StaticCell::new();

#[embassy_executor::task]
pub(super) async fn stack_runner(mut runner: Runner<'static, WifiDevice<'static>>) {
    runner.run().await;
}

/// Initialize and own the Wi-Fi driver. Missing credentials or unrecoverable
/// startup errors disable Wi-Fi without disrupting the LED.
#[embassy_executor::task]
pub async fn run(peripheral: WIFI<'static>, spawner: Spawner, boot: Option<(Record, bool)>) {
    WIFI_HEALTH.signal(Health::Starting);
    let persistent = boot.is_some();
    let (mut record, gesture) = boot.unwrap_or_default();
    if record.confirmed.is_none() {
        record.confirmed = cfg::SSID
            .zip(cfg::PASSWORD)
            .and_then(|(s, p)| Credentials::new(s, p));
    }
    let setup = gesture || record.setup || (record.confirmed.is_none() && record.pending.is_none());
    if setup && !persistent {
        WIFI_HEALTH.signal(Health::Degraded);
        esp_println::println!("Wi-Fi setup requires verified persistent storage");
        return;
    }

    let radio = match esp_radio::init() {
        Ok(radio) => RADIO.init(radio), // Exactly one initialization in the single task.
        Err(error) => {
            esp_println::println!("Radio initialization failed: {:?}", error);
            WIFI_HEALTH.signal(Health::Degraded);
            return;
        }
    };
    let (mut controller, interfaces) =
        match esp_radio::wifi::new(radio, peripheral, Config::default()) {
            Ok(value) => value,
            Err(error) => {
                esp_println::println!("Wi-Fi initialization failed: {:?}", error);
                WIFI_HEALTH.signal(Health::Degraded);
                return;
            }
        };
    let rng = Rng::new();
    let seed = (u64::from(rng.random()) << 32) | u64::from(rng.random());
    if setup {
        record.pending = None;
        provision::run(&mut controller, interfaces.ap, spawner, record, seed).await;
        WIFI_HEALTH.signal(Health::Degraded);
        return;
    }
    let trial = record.pending.is_some();
    let Some(credentials) = record.pending.as_ref().or(record.confirmed.as_ref()) else {
        WIFI_HEALTH.signal(Health::Degraded);
        return;
    };
    let client = ClientConfig::default()
        .with_ssid(credentials.ssid.as_str().into())
        .with_password(credentials.password.as_str().into())
        .with_auth_method(AuthMethod::Wpa2Personal);
    if controller.set_config(&ModeConfig::Client(client)).is_err() {
        WIFI_HEALTH.signal(Health::Degraded);
        if trial {
            reject_trial(record).await;
        }
        return;
    }

    let (stack, runner) = embassy_net::new(
        interfaces.sta,
        embassy_net::Config::dhcpv4(Default::default()),
        RESOURCES.init(StackResources::new()), // Initialized once by this task.
        seed,
    );
    if let Err(error) = spawner.spawn(stack_runner(runner)) {
        esp_println::println!("Network runner spawn failed: {:?}", error);
        WIFI_HEALTH.signal(Health::Degraded);
        return;
    }

    if !trial {
        spawn_mqtt(spawner, stack);
    }
    lifecycle(&mut controller, stack, spawner, record, trial).await;
}

fn spawn_mqtt(spawner: Spawner, stack: Stack<'static>) {
    if let Err(error) = spawner.spawn(crate::network::mqtt::run(stack)) {
        esp_println::println!("MQTT spawn failed: {:?}", error);
        crate::system::supervisor::MQTT_HEALTH.signal(Health::Degraded);
    }
}

async fn reject_trial(mut record: Record) {
    record.pending = None;
    record.setup = true;
    if provision::save(record).await {
        esp_println::println!("Wi-Fi trial failed; reopening setup");
        esp_hal::system::software_reset();
    }
    esp_println::println!("Wi-Fi trial persistence failed; reset to retry");
    core::future::pending::<()>().await;
}

async fn lifecycle(
    controller: &mut WifiController<'static>,
    stack: Stack<'static>,
    spawner: Spawner,
    mut record: Record,
    mut trial: bool,
) -> ! {
    use WifiEvent::*;
    use WifiState::*;
    let mut state = Starting;
    loop {
        let event = match state {
            Starting => {
                match with_timeout(
                    Duration::from_millis(cfg::START_TIMEOUT_MS),
                    controller.start_async(),
                )
                .await
                {
                    Ok(Ok(())) => Started,
                    Ok(Err(error)) => {
                        esp_println::println!("Wi-Fi start failed: {:?}", error);
                        Failed
                    }
                    Err(_) => Timeout,
                }
            }
            Connecting => {
                esp_println::println!("Wi-Fi connecting");
                match with_timeout(
                    Duration::from_millis(cfg::CONNECT_TIMEOUT_MS),
                    controller.connect_async(),
                )
                .await
                {
                    Ok(Ok(())) => Associated,
                    Ok(Err(error)) => {
                        esp_println::println!("Wi-Fi association failed: {:?}", error);
                        Failed
                    }
                    Err(_) => Timeout,
                }
            }
            AcquiringIp => {
                let deadline = Instant::now() + Duration::from_millis(cfg::DHCP_TIMEOUT_MS);
                loop {
                    if !matches!(controller.is_connected(), Ok(true)) {
                        break LinkLost;
                    }
                    if stack.is_link_up() && stack.config_v4().is_some() {
                        break IpReady;
                    }
                    if Instant::now() >= deadline {
                        break Timeout;
                    }
                    Timer::after_millis(cfg::HEALTH_POLL_MS).await;
                }
            }
            Online => {
                if trial {
                    record.confirmed = record.pending.take();
                    record.setup = false;
                    if !provision::save(record.clone()).await {
                        WIFI_HEALTH.signal(Health::Degraded);
                        esp_println::println!("Wi-Fi trial commit failed; reset to retry");
                        core::future::pending::<()>().await;
                    }
                    trial = false;
                    spawn_mqtt(spawner, stack);
                }
                if let Some(config) = stack.config_v4() {
                    esp_println::println!("Wi-Fi online: {}", config.address);
                }
                WIFI_HEALTH.signal(Health::Operational);
                loop {
                    Timer::after_millis(cfg::HEALTH_POLL_MS).await;
                    if !matches!(controller.is_connected(), Ok(true))
                        || !stack.is_link_up()
                        || stack.config_v4().is_none()
                    {
                        break LinkLost;
                    }
                }
            }
            Recovering => {
                WIFI_HEALTH.signal(Health::Degraded);
                if trial {
                    reject_trial(record.clone()).await;
                }
                // A timed-out async driver operation may still be in flight.
                // Stop the station and wait for confirmation before restarting.
                let stopped = match controller.is_started() {
                    Ok(false) => true,
                    _ => match with_timeout(
                        Duration::from_millis(cfg::STOP_TIMEOUT_MS),
                        controller.stop_async(),
                    )
                    .await
                    {
                        Ok(Ok(())) => true,
                        Ok(Err(error)) => {
                            esp_println::println!("Wi-Fi stop failed: {:?}", error);
                            false
                        }
                        Err(_) => false,
                    },
                };
                if stopped {
                    Timer::after_millis(cfg::RETRY_MS).await;
                    RecoveryComplete
                } else {
                    RecoveryFailed
                }
            }
            Fault => {
                WIFI_HEALTH.signal(Health::Degraded);
                esp_println::println!("Wi-Fi terminal fault; reset to retry");
                core::future::pending::<()>().await;
                // pending never completes; keep a defined fallback.
                RecoveryFailed
            }
        };
        state = match transition(state, event) {
            Ok(next) => {
                esp_println::println!("Wi-Fi: {:?} -> {:?}", state, next);
                next
            }
            Err(_) => Fault,
        };
    }
}
