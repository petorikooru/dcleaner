//! Board-specific pin and peripheral ownership. Edit the board_pins! invocation
//! below to change GPIO assignments. Duplicate pins fail at compile time.
use embassy_executor::Spawner;
use esp_hal::{
    gpio::{Input, InputConfig, Level, Output, OutputConfig, Pin, Pull},
    peripherals::{Peripherals, WIFI},
    rmt::{Channel, Error, Rmt, Tx, TxChannelConfig, TxChannelCreator},
    time::Rate,
    timer::timg::TimerGroup,
    Async,
};

pub struct Board {
    pub led: Channel<'static, Async, Tx>,
    pub wifi: WIFI<'static>,
    pub flash: esp_storage::FlashStorage<'static>,
}

macro_rules! board_pins {
    (sda: $sda:ident, scl: $scl:ident, battery: $battery:ident, led: $led:ident,
        ain1: $ain1:ident, ain2: $ain2:ident, bin1: $bin1:ident, bin2: $bin2:ident,
        sleep: $sleep:ident, fault: $fault:ident, blower: $blower:ident,
        wheel_left: $wheel_left:ident, wheel_right: $wheel_right:ident) => {
        pub type SdaPin = esp_hal::peripherals::$sda<'static>;
        pub type SclPin = esp_hal::peripherals::$scl<'static>;
        pub type BatteryPin = esp_hal::peripherals::$battery<'static>;

        /// Runtime owns TIMG0 timer 0; LED owns RMT0; sensors share I2C0 and
        /// battery owns ADC1. Remaining network and OTA resources are returned.
        pub fn initialize(p: Peripherals, spawner: Spawner) -> Result<Board, Error> {
            let sleep = Output::new(p.$sleep, Level::Low, OutputConfig::default());
            let blower = Output::new(p.$blower, Level::Low, OutputConfig::default());
            let fault = Input::new(p.$fault, InputConfig::default().with_pull(Pull::Up));
            let timers = TimerGroup::new(p.TIMG0);
            esp_rtos::start(timers.timer0);
            let rmt = Rmt::new(p.RMT, Rate::from_mhz(80))?.into_async();
            let config = TxChannelConfig::default()
                .with_clk_divider(1)
                .with_idle_output(true)
                .with_idle_output_level(Level::Low);
            let led = rmt.channel0.configure_tx(p.$led, config)?;
            if let Err(error) = spawner.spawn(crate::actuators::motor_driver::run(
                p.LEDC, p.$ain1.degrade(), p.$ain2.degrade(), p.$bin1.degrade(),
                p.$bin2.degrade(), sleep, fault,
            )) {
                esp_println::println!("Motor task spawn failed: {:?}", error);
            }
            if let Err(error) = spawner.spawn(crate::actuators::blower::run(blower)) {
                esp_println::println!("Blower task spawn failed: {:?}", error);
            }
            let switches = if crate::config::lift::WHEEL_SWITCHES_ENABLED {
                Some((
                    Input::new(p.$wheel_left, InputConfig::default().with_pull(Pull::Up)),
                    Input::new(p.$wheel_right, InputConfig::default().with_pull(Pull::Up)),
                ))
            } else { None };
            if let Err(error) = spawner.spawn(crate::lift::run(switches)) {
                esp_println::println!("Lift monitor spawn failed: {:?}", error);
            }
            crate::sensors::spawn(spawner, p.I2C0, p.$sda, p.$scl, p.ADC1, p.$battery);
            Ok(Board { led, wifi: p.WIFI, flash: esp_storage::FlashStorage::new(p.FLASH) })
        }
    };
}

// YD ESP32-S3: select exposed, unused pins. Battery must be ADC1 GPIO1–10.
// Do not use strapping, USB, reserved flash/PSRAM pins or the same GPIO twice.
board_pins!(
    sda: GPIO8,
    scl: GPIO9,
    battery: GPIO4,
    led: GPIO48,
    ain1: GPIO10, ain2: GPIO11,
    bin1: GPIO12, bin2: GPIO13,
    sleep: GPIO14, fault: GPIO15, blower: GPIO16,
    wheel_left: GPIO17, wheel_right: GPIO18
);
