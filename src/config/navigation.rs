//! Supervised experimental coverage. Confirm motor polarity, gyro mounting,
//! stopping distance, physical cutoff and a flat enclosed test area first.
pub const ENABLED: bool = false;
pub const FORWARD_DUTY: i8 = 20;
pub const TURN_DUTY: i8 = 18;
pub const LEFT_POLARITY: i8 = 1;
pub const RIGHT_POLARITY: i8 = 1;
// Z-up MPU6050 convention: clockwise turns decrease yaw.
pub const RIGHT_YAW_SIGN: f32 = -1.0;
pub const WALL_MM: u32 = 250;
pub const HARD_STOP_MM: u32 = 120;
pub const TURN_TOLERANCE_DEG: f32 = 8.0;
pub const MAX_HEADING_ERROR_DEG: f32 = 25.0;
pub const SHIFT_MS: u64 = 600; // Time, NOT measured distance; calibrate on floor.
pub const SETTLE_MS: u64 = 650;
pub const TURN_TIMEOUT_MS: u64 = 4_000;
pub const SWEEP_TIMEOUT_MS: u64 = 15_000;
pub const SESSION_MS: u64 = 60_000;
pub const TICK_MS: u64 = 20;
pub const LEASE_MS: u16 = 100;
pub const BROKER_HEARTBEAT_MS: u64 = 2_000;
// Conservative experimental pack-voltage guard, NOT per-cell protection.
pub const MIN_PACK_V: f32 = 13.2;
pub const BLOWER_ENABLED: bool = false;
