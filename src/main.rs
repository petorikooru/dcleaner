//! Firmware composition root: initialize resources and spawn component tasks.
#![no_std]
#![no_main]

mod actuators;
mod config;
mod lift;
mod navigation;
mod network;
mod ota;
mod sensors;
mod system;

use embassy_executor::Spawner;
use embassy_time::Timer;
use esp_backtrace as _;

esp_bootloader_esp_idf::esp_app_desc!();

#[esp_rtos::main]
async fn main(spawner: Spawner) -> ! {
    esp_alloc::heap_allocator!(size: 144 * 1024);
    let peripherals = esp_hal::init(esp_hal::Config::default());
    esp_println::println!("Boot: dcleaning firmware");
    match config::hardware::initialize(peripherals, spawner) {
        Ok(mut board) => {
            let wifi_boot = network::provision::storage::boot(&mut board.flash).ok();
            if wifi_boot.is_none() {
                esp_println::println!("Wi-Fi persistent storage unavailable; using build defaults");
            }
            if let Err(error) = spawner.spawn(ota::run(board.flash)) {
                esp_println::println!("OTA spawn failed: {:?}", error);
                ota::INDICATOR_FAULT.store(true, core::sync::atomic::Ordering::Release);
            }
            if let Err(error) = spawner.spawn(navigation::run()) {
                esp_println::println!("Navigation spawn failed: {:?}", error);
            }
            match spawner.spawn(actuators::led::run(board.led)) {
                Ok(()) => {
                    if let Err(error) =
                        spawner.spawn(network::wifi::run(board.wifi, spawner, wifi_boot))
                    {
                        esp_println::println!("Wi-Fi spawn failed: {:?}", error);
                        system::supervisor::WIFI_HEALTH
                            .signal(system::supervisor::Health::Degraded);
                    }
                    system::supervisor::run().await
                }
                Err(error) => esp_println::println!("LED spawn failed: {:?}", error),
            }
        }
        Err(error) => esp_println::println!("LED initialization failed: {:?}", error),
    }

    // Startup failure is terminal for this milestone; remain observable
    // without spinning or repeatedly initializing owned peripherals.
    loop {
        Timer::after_secs(5).await;
        esp_println::println!("System: CriticalFault; reset to retry");
    }
}
