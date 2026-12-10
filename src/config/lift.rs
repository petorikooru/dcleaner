//! Lift protection. Verify switch mechanics and IMU orientation before use.
//! The IMU heuristic cannot prove floor contact.
pub const WHEEL_SWITCHES_ENABLED: bool = false;
// Only effective with two verified wheel switches. Opt in after testing.
pub const AUTO_RESUME_WITH_SWITCHES: bool = false;
pub const UP_SIGN: f32 = 1.0;
pub const POLL_MS: u64 = 10;
pub const MONITOR_MAX_AGE_MS: u64 = 50;
pub const STABLE_MS: u64 = 1_000;
