//! Bench limits; do not enable until wiring, power ratings and emergency
//! isolation have been verified. These are not current limits.
pub const BENCH_ENABLED: bool = false;
/// Motors are rated 3-5 V and VIN is 5 V, so 100% is within rating. Stall
/// current and USB/supply capability are not checked by firmware.
pub const MAX_DUTY_PERCENT: u8 = 100;
pub const MAX_LEASE_MS: u16 = 5_000;
pub const POLL_MS: u64 = 10;
pub const PWM_HZ: u32 = 20_000;
pub const WAKE_MS: u64 = 2;
pub const BETWEEN_RUNS_MS: u64 = 500;
