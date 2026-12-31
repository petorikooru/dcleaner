//! MQTT lifecycle and strict broker endpoint parsing.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    WaitingForWifi,
    Connecting,
    Online,
    Backoff,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    NetworkReady,
    Connected,
    Failed,
    Retry,
}

pub fn transition(state: State, event: Event) -> Option<State> {
    use Event::*;
    use State::*;
    match (state, event) {
        (WaitingForWifi, NetworkReady) => Some(Connecting),
        (Connecting, Connected) => Some(Online),
        (Connecting | Online, Failed) => Some(Backoff),
        (Backoff, Retry) => Some(WaitingForWifi),
        _ => None,
    }
}

/// Only DNS hostnames and TLS port 8883 are supported. No plaintext fallback.
pub fn broker_host(value: &str) -> Option<&str> {
    let host = value.strip_prefix("mqtts://").unwrap_or(value);
    let host = host.strip_suffix(":8883").unwrap_or(host);
    if host.len() > 253 || !host.contains('.') || host.ends_with('.') {
        return None;
    }
    if host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    }) && host.bytes().any(|b| b.is_ascii_alphabetic())
    {
        Some(host)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints() {
        assert_eq!(
            broker_host("mqtts://mqtt.example.com:8883"),
            Some("mqtt.example.com")
        );
        assert_eq!(broker_host("mqtt.example.com"), Some("mqtt.example.com"));
        for value in [
            "mqtt://mqtt.example.com",
            "mqtt.example.com:1883",
            "mqtt.example.com/path",
            "127.0.0.1",
            "bad..example.com",
            "user@mqtt.example.com",
        ] {
            assert_eq!(broker_host(value), None);
        }
    }

    #[test]
    fn lifecycle() {
        use Event::*;
        use State::*;
        for (s, e, n) in [
            (WaitingForWifi, NetworkReady, Connecting),
            (Connecting, Connected, Online),
            (Connecting, Failed, Backoff),
            (Online, Failed, Backoff),
            (Backoff, Retry, WaitingForWifi),
        ] {
            assert_eq!(transition(s, e), Some(n));
        }
        assert_eq!(transition(Online, Connected), None);
    }
}
