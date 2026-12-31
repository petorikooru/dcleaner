//! Bench limits; do not enable until wiring, power ratings and emergency
//! isolation have been verified. These are not current limits.
pub const BENCH_ENABLED: bool = true;
/// Motors are rated 3-5 V and VIN is 5 V, so 100% is within rating. Stall
/// current and USB/supply capability are not checked by firmware.
pub const MAX_DUTY_PERCENT: u8 = 100;
pub const MAX_LEASE_MS: u16 = 5_000;
pub const POLL_MS: u64 = 10;
pub const UNO_ADDRESS: u8 = 0x2A;
pub const MOTOR_BUS_HZ: u32 = 100_000;
/// Margin taken off the remaining lease before it is sent to the Uno.
pub const LINK_TIMEOUT_MS: u64 = 8;
/// Wall-clock limit for one transfer, including time the executor spends busy
/// elsewhere. A late frame can outlive the ESP lease by this minus the margin.
pub const LINK_TRANSFER_TIMEOUT_MS: u64 = 30;
pub const RECOVERY_DELAY_MS: u64 = 100;
pub const RECOVERY_REPLIES: u8 = 5;
pub const REMOTE_LEASE_MS: u64 = 75;
pub const BETWEEN_RUNS_MS: u64 = 500;
