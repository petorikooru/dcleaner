//! Supervised manual floor driving. Never enable before physical validation.
pub const ENABLED: bool = true;
// No rear/side/cliff sensors exist. Only enable these in a validated enclosed
// test area with a present operator and independent physical power cutoff.
pub const ALLOW_REVERSE: bool = true;
pub const ALLOW_TURNS: bool = true;
pub const MAX_DUTY: u8 = 100;
pub const LEASE_MS: u16 = 750;
pub const CHALLENGE_MS: u64 = 2_000;
pub const MIN_RANGE_MM: u32 = 250;
