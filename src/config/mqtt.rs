//! MQTT v5 connection configuration. Never log authentication values.

pub const BROKER: Option<&str> = option_env!("MQTT_BROKER");
pub const USER: Option<&str> = option_env!("MQTT_USER");
pub const PASSWORD: Option<&str> = option_env!("MQTT_PASSWORD");
pub const CA_DER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mqtt-ca.der"));
pub const PORT: u16 = 8883;
pub const KEEP_ALIVE_SECS: u16 = 30;
pub const IO_TIMEOUT_SECS: u64 = 20;
pub const RETRY_SECS: u64 = 5;
pub const TCP_BUFFER: usize = 4096;
pub const MAX_PACKET: u32 = 8192; // 4 KiB OTA chunk + nonce, offset and MQTT headers
pub const TOPIC: Option<&str> = option_env!("MQTT_TOPIC");
pub const STATUS_INTERVAL_SECS: u64 = 5;
pub const TELEMETRY_INTERVAL_SECS: u64 = 2;
