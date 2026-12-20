//! Supervised manual floor driving. Never enable before physical validation.
pub const ENABLED: bool = false;
// No rear/side/cliff sensors exist. Only enable these in a validated enclosed
// test area with a present operator and independent physical power cutoff.
pub const ALLOW_REVERSE: bool = false;
pub const ALLOW_TURNS: bool = false;
pub const MAX_DUTY: u8 = 20;
pub const LEASE_MS: u16 = 750;
pub const CHALLENGE_MS: u64 = 2_000;
pub const MIN_RANGE_MM: u32 = 250;
