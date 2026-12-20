//! Lift protection. Verify switch mechanics and IMU orientation before use.
//! The IMU heuristic cannot prove floor contact.
pub const WHEEL_SWITCHES_ENABLED: bool = false;
// Temporary supervised development build only. IMU-based pickup/tilt detection
// is not enforced while this flag is true. Physical contact switches (if
// configured) and monitor freshness still block motion. Restore false before
// normal use. No remote override; physical isolation/cutoff required.
pub const TEST_DISABLE_IMU_LIFT_INTERLOCK: bool = true;
// Only effective with two verified wheel switches. Opt in after testing.
pub const AUTO_RESUME_WITH_SWITCHES: bool = false;
pub const UP_SIGN: f32 = 1.0;
pub const POLL_MS: u64 = 10;
pub const MONITOR_MAX_AGE_MS: u64 = 50;
pub const STABLE_MS: u64 = 1_000;
