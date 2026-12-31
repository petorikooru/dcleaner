//! Sensor settings. GPIO assignments are in config/hardware.rs.

/// All I²C addresses are 7-bit.
pub const VL53L1X_ADDRESS: u8 = 0x29;
/// Select sensor-side I/O mode for the breakout; not its VIN rating.
pub const VL53L1X_IO_2V8: bool = true;
pub const MPU6050_ADDRESSES: [u8; 2] = [0x68, 0x69];
pub const BMP280_ADDRESSES: [u8; 2] = [0x76, 0x77];
pub const I2C_HZ: u32 = 100_000;
pub const I2C_TIMEOUT_MS: u64 = 100;
pub const I2C_STRETCH_CYCLES: u32 = 100;
pub const RETRY_MS: u64 = 1_000;
pub const DISTANCE_PERIOD_MS: u32 = 150; // Must exceed the 100 ms timing budget.
pub const IMU_PERIOD_MS: u64 = 20;
pub const IMU_CAL_SAMPLES: u32 = 100;
pub const BAROMETER_PERIOD_MS: u64 = 1_000;
pub const BATTERY_PERIOD_MS: u64 = 1_000;
pub const BATTERY_SAMPLES: u32 = 16;
/// Upper resistor (pack positive to ADC), lower (ADC to pack negative).
pub const BATTERY_R_TOP_OHM: u32 = 100_000;
pub const BATTERY_R_BOTTOM_OHM: u32 = 20_000;
pub const BATTERY_GAIN: f32 = 1.0;
pub const BATTERY_OFFSET_V: f32 = 0.2;
/// Maximum supported measured ADC voltage at 11 dB attenuation. 4S full
/// (16.8 V) through 100k/20k is 2.8 V, near the top of the usable range.
pub const BATTERY_ADC_MAX_MV: u16 = 3_000;

/// Defaults until a profile is saved in the local setup portal.
pub const USE_HCSR04: bool = true;
pub const ENABLE_BMP280: bool = false;
pub const ENABLE_MPU6050: bool = true;
pub const QUIET_HINTS: bool = false;

use core::sync::atomic::{AtomicU8, Ordering};
const DEFAULTS: u8 = USE_HCSR04 as u8
    | ((ENABLE_BMP280 as u8) << 1)
    | ((ENABLE_MPU6050 as u8) << 2)
    | ((QUIET_HINTS as u8) << 3);
static PROFILE: AtomicU8 = AtomicU8::new(DEFAULTS);
pub fn initialize(saved: Option<u8>) {
    PROFILE.store(saved.unwrap_or(DEFAULTS), Ordering::Release);
}
pub fn profile() -> u8 {
    PROFILE.load(Ordering::Acquire)
}
pub fn sonar() -> bool {
    profile() & 1 != 0
}
pub fn bmp() -> bool {
    profile() & 2 != 0
}
pub fn imu() -> bool {
    profile() & 4 != 0
}
