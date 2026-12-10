//! Firmware timing and status LED palette. RGB order; WS2812 driver encodes GRB.
use dcleaning::led_fsm::Indicator;

pub const LED_RETRY_MS: u64 = 1_000;
pub const INDICATOR_POLL_MS: u64 = 200;
pub const SENSOR_STARTUP_GRACE_MS: u64 = 10_000;

pub const fn indicator_rgb(state: Indicator) -> [u8; 3] {
    match state {
        Indicator::Boot => [24, 24, 24],
        Indicator::Connecting => [48, 24, 0],
        Indicator::Provisioning => [0, 40, 32],
        Indicator::Running => [0, 0, 48],
        Indicator::Updating => [32, 0, 32],
        Indicator::Error => [64, 0, 0],
    }
}
