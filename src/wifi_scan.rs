//! Bounded, hardware-independent provisioning scan results.
use heapless::{String, Vec};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    Wpa2,
    WpaMixed,
    Wpa2Wpa3,
    Open,
    Unsupported,
}

impl Security {
    pub const fn compatible(self) -> bool {
        matches!(self, Self::Wpa2 | Self::WpaMixed | Self::Wpa2Wpa3)
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Wpa2 => "WPA2",
            Self::WpaMixed => "WPA/WPA2",
            Self::Wpa2Wpa3 => "WPA2/WPA3",
            Self::Open => "Open",
            Self::Unsupported => "Unsupported",
        }
    }
}

/// Only non-sensitive network metadata is exposed to the setup page.
#[derive(Clone, Debug, Serialize)]
pub struct Network {
    pub ssid: String<32>,
    pub rssi: i8,
    pub security: &'static str,
    pub compatible: bool,
}

impl Network {
    pub fn new(ssid: &str, rssi: i8, security: Security) -> Option<Self> {
        if ssid.is_empty() || ssid.len() > 32 || ssid.chars().any(char::is_control) {
            return None;
        }
        let mut name = String::new();
        name.push_str(ssid).ok()?;
        Some(Self {
            ssid: name,
            rssi,
            security: security.label(),
            compatible: security.compatible(),
        })
    }
}

/// Keep the strongest unique SSIDs, preferring WPA2-compatible candidates.
pub fn insert<const N: usize>(networks: &mut Vec<Network, N>, candidate: Network) {
    let rank = |n: &Network| (n.compatible, n.rssi);
    if let Some(index) = networks.iter().position(|n| n.ssid == candidate.ssid) {
        if rank(&candidate) > rank(&networks[index]) {
            networks[index] = candidate;
        }
    } else if !networks.is_full() {
        let _ = networks.push(candidate);
    } else if let Some((index, weakest)) = networks.iter().enumerate()
        .min_by_key(|(_, n)| rank(n)) {
        if rank(&candidate) > rank(weakest) {
            networks[index] = candidate;
        }
    }
    networks.sort_unstable_by(|a, b| rank(b).cmp(&rank(a)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_deduplication_and_compatibility() {
        let mut found = Vec::<Network, 2>::new();
        for (name, signal, security) in [
            ("Home", -80, Security::Wpa2),
            ("Home", -40, Security::Wpa2),
            ("Open", -20, Security::Open),
            ("Office", -70, Security::Wpa2Wpa3),
        ] {
            insert(&mut found, Network::new(name, signal, security).unwrap());
        }
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].ssid.as_str(), "Home");
        assert_eq!(found[0].rssi, -40);
        assert_eq!(found[1].ssid.as_str(), "Office");
        assert!(Network::new("", -20, Security::Wpa2).is_none());
        assert!(Network::new("bad\nssid", -20, Security::Wpa2).is_none());
    }
}
