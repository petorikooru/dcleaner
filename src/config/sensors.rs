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
pub const BATTERY_OFFSET_V: f32 = 0.0;
/// Maximum supported measured ADC voltage at 11 dB attenuation. 4S full
/// (16.8 V) through 100k/20k is 2.8 V, near the top of the usable range.
pub const BATTERY_ADC_MAX_MV: u16 = 3_000;
