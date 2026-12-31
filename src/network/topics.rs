//! Bounded MQTT topic construction. MQTT_TOPIC is a base, not a full topic.

use heapless::String;
use rust_mqtt::types::{MqttString, TopicName};

const CAPACITY: usize = 160;

pub struct Topics {
    pub base: String<CAPACITY>,
    pub ota_chunk: String<CAPACITY>,
    pub ota_ack: String<CAPACITY>,
    pub cmd: String<CAPACITY>,
    pub status: String<CAPACITY>,
    pub telemetry: String<CAPACITY>,
    pub event: String<CAPACITY>,
    pub availability: String<CAPACITY>,
}

fn name(base: &str, suffix: &str) -> Option<String<CAPACITY>> {
    let mut result = String::new();
    result.push_str(base).ok()?;
    result.push('/').ok()?;
    result.push_str(suffix).ok()?;
    Some(result)
}

impl Topics {
    pub fn new(configured: Option<&str>, user: &str) -> Option<Self> {
        let mut default = String::<CAPACITY>::new();
        let base = match configured {
            Some(base) => base,
            None => {
                if user.contains('/') {
                    return None;
                }
                default.push_str("roomba/").ok()?;
                default.push_str(user).ok()?;
                default.as_str()
            }
        };
        // Reject empty segments and wildcards, including a trailing slash.
        if base.is_empty()
            || base.starts_with('$')
            || base.split('/').any(|segment| segment.is_empty())
            || base
                .bytes()
                .any(|b| b == b'+' || b == b'#' || b < 32 || b == 127)
        {
            return None;
        }
        Some(Self {
            base: {
                let mut value = String::new();
                value.push_str(base).ok()?;
                value
            },
            ota_chunk: name(base, "ota/chunk")?,
            ota_ack: name(base, "ota/ack")?,
            cmd: name(base, "cmd")?,
            status: name(base, "status")?,
            telemetry: name(base, "telemetry")?,
            event: name(base, "event")?,
            availability: name(base, "availability")?,
        })
    }
}

pub fn topic_name(value: &str) -> Option<TopicName<'_>> {
    TopicName::new(MqttString::from_str(value).ok()?)
}
