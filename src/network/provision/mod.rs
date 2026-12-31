//! Provisioning AP services and storage request interface. The OTA task
//! remains the sole flash owner after boot.
mod dhcp;
mod diagnostics;
mod dns;
mod http;
mod scan;
pub mod storage;

use core::sync::atomic::{AtomicBool, Ordering};
use dcleaning::wifi_credentials::Record;
use embassy_executor::Spawner;
use embassy_net::{Ipv4Address, Ipv4Cidr, StaticConfigV4};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::{with_timeout, Duration, Timer};
use esp_radio::wifi::{
    AccessPointConfig, AuthMethod, ClientConfig, ModeConfig, WifiController, WifiDevice,
};
use heapless::String;

pub const IP: Ipv4Address = Ipv4Address::new(192, 168, 4, 1);
pub static ACTIVE: AtomicBool = AtomicBool::new(false);
pub static SAVE_RESULT: Signal<CriticalSectionRawMutex, bool> = Signal::new();

pub async fn save(record: Record) -> bool {
    SAVE_RESULT.reset();
    if with_timeout(
        Duration::from_secs(5),
        crate::ota::REQUEST.send(crate::ota::Request::WifiSave(record)),
    )
    .await
    .is_err()
    {
        return false;
    }
    matches!(
        with_timeout(Duration::from_secs(5), SAVE_RESULT.wait()).await,
        Ok(true)
    )
}

pub async fn run(
    controller: &mut WifiController<'static>,
    device: WifiDevice<'static>,
    spawner: Spawner,
    record: Record,
    seed: u64,
) {
    ACTIVE.store(true, Ordering::Release);
    crate::actuators::control::stop();
    let mac = esp_radio::wifi::sta_mac();
    let mut name = String::<32>::new();
    use core::fmt::Write;
    if write!(name, "dcleaner-{:02X}{:02X}", mac[4], mac[5]).is_err() {
        return;
    }
    let Some(password) = option_env!("WIFI_SETUP_PASSWORD")
        .filter(|p| dcleaning::wifi_fsm::valid_credentials("setup", p))
    else {
        esp_println::println!("Wi-Fi setup disabled: configure a unique WIFI_SETUP_PASSWORD");
        ACTIVE.store(false, Ordering::Release);
        return;
    };
    let ap = AccessPointConfig::default()
        .with_ssid(name.as_str().into())
        .with_password(password.into())
        .with_auth_method(AuthMethod::Wpa2Personal)
        .with_max_connections(1);
    // AP+STA is required by the ESP scan driver. STA stays disconnected;
    // no STA stack, DHCP client, routing or MQTT is started during setup.
    let scan_available = controller
        .set_config(&ModeConfig::ApSta(ClientConfig::default(), ap.clone()))
        .is_ok();
    if (!scan_available && controller.set_config(&ModeConfig::AccessPoint(ap)).is_err())
        || !matches!(
            with_timeout(Duration::from_secs(5), controller.start_async()).await,
            Ok(Ok(()))
        )
    {
        esp_println::println!("Wi-Fi setup AP start failed");
        ACTIVE.store(false, Ordering::Release);
        return;
    }
    let (stack, runner) = embassy_net::new(
        device,
        embassy_net::Config::ipv4_static(StaticConfigV4 {
            address: Ipv4Cidr::new(IP, 24),
            gateway: None,
            dns_servers: Default::default(),
        }),
        super::wifi::RESOURCES.init(embassy_net::StackResources::new()),
        seed,
    );
    if spawner.spawn(super::wifi::stack_runner(runner)).is_err()
        || spawner.spawn(dhcp::run(stack)).is_err()
        || spawner.spawn(dns::run(stack)).is_err()
    {
        esp_println::println!("Wi-Fi setup service spawn failed");
        let _ = controller.stop_async().await;
        ACTIVE.store(false, Ordering::Release);
        return;
    }
    esp_println::println!("Wi-Fi setup: {} / http://192.168.4.1", name);
    http::run(stack, record, controller, scan_available).await;
    Timer::after_millis(300).await;
    esp_hal::system::software_reset();
}
