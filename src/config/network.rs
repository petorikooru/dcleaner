//! Station configuration; secrets are provided through the root .env or build environment.

pub const SSID: Option<&str> = option_env!("WIFI_SSID");
pub const PASSWORD: Option<&str> = option_env!("WIFI_PASSWORD");
pub const CONNECT_TIMEOUT_MS: u64 = 20_000;
pub const DHCP_TIMEOUT_MS: u64 = 30_000;
pub const START_TIMEOUT_MS: u64 = 5_000;
pub const STOP_TIMEOUT_MS: u64 = 5_000;
pub const RETRY_MS: u64 = 5_000;
pub const HEALTH_POLL_MS: u64 = 1_000;
pub const SOCKET_COUNT: usize = 4;

// Provisioning scanner limits. Scan only when the local setup page requests it.
pub const SETUP_SCAN_MAX_RESULTS: usize = 32;
pub const SETUP_SCAN_MAX_NETWORKS: usize = 16;
pub const SETUP_SCAN_TIMEOUT_MS: u64 = 8_000;
pub const SETUP_SCAN_COOLDOWN_MS: u64 = 3_000;
