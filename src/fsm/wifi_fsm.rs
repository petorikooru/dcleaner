//! Pure state transitions for station lifecycle; independent of hardware.

/// Driver lifecycle, including a terminal fault that requires a reset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WifiState {
    Starting,
    Connecting,
    AcquiringIp,
    Online,
    Recovering,
    Fault,
}

/// Outcomes from driver operations or timer events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WifiEvent {
    Started,
    Associated,
    IpReady,
    Failed,
    Timeout,
    LinkLost,
    RecoveryComplete,
    RecoveryFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidTransition;

/// Accepts only documented state/event combinations.
pub fn transition(state: WifiState, event: WifiEvent) -> Result<WifiState, InvalidTransition> {
    use WifiEvent::*;
    use WifiState::*;
    match (state, event) {
        (Starting, Started) => Ok(Connecting),
        (Connecting, Associated) => Ok(AcquiringIp),
        (AcquiringIp, IpReady) => Ok(Online),
        (Starting | Connecting | AcquiringIp, Failed | Timeout) => Ok(Recovering),
        (AcquiringIp | Online, LinkLost) => Ok(Recovering),
        (Online, Failed) => Ok(Recovering),
        (Recovering, RecoveryComplete) => Ok(Starting),
        (Recovering, RecoveryFailed) => Ok(Fault),
        _ => Err(InvalidTransition),
    }
}

/// WPA2 passphrase and SSID constraints for the supported configuration.
pub fn valid_credentials(ssid: &str, password: &str) -> bool {
    (1..=32).contains(&ssid.len())
        && (8..=63).contains(&password.len())
        && password.bytes().all(|byte| (32..=126).contains(&byte))
        && !ssid.contains('\0')
}

#[cfg(test)]
mod tests {
    use super::{transition, valid_credentials, WifiEvent::*, WifiState::*};

    #[test]
    fn lifecycle_and_recovery() {
        for (state, event, next) in [
            (Starting, Started, Connecting),
            (Connecting, Associated, AcquiringIp),
            (AcquiringIp, IpReady, Online),
            (Online, LinkLost, Recovering),
            (AcquiringIp, LinkLost, Recovering),
            (Online, Failed, Recovering),
            (Recovering, RecoveryComplete, Starting),
            (Recovering, RecoveryFailed, Fault),
        ] {
            assert_eq!(transition(state, event), Ok(next));
        }
        for state in [Starting, Connecting, AcquiringIp] {
            assert_eq!(transition(state, Timeout), Ok(Recovering));
            assert_eq!(transition(state, Failed), Ok(Recovering));
        }
        assert!(transition(Online, Started).is_err());
        assert!(transition(Fault, RecoveryComplete).is_err());
    }

    #[test]
    fn credentials() {
        assert!(valid_credentials("router", "password"));
        assert!(!valid_credentials("", "password"));
        assert!(!valid_credentials("router", "short"));
        assert!(!valid_credentials("router", "bad\0password"));
    }
}
