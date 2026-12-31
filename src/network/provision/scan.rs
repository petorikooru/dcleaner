//! The provisioning task exclusively owns the Wi-Fi controller. Scans are
//! serialized with HTTP requests; the disconnected STA is never associated.
use crate::config::network as cfg;
use dcleaning::wifi_scan::{insert, Network, Security};
use embassy_time::{with_timeout, Duration, Instant};
use esp_radio::wifi::{AuthMethod, ScanConfig, WifiController};
use heapless::Vec;
use serde::Serialize;

pub struct Scanner {
    networks: Vec<Network, { cfg::SETUP_SCAN_MAX_NETWORKS }>,
    last_scan: Option<Instant>,
    available: bool,
    failed: bool,
}

/// A status-only snapshot; SSIDs and BSSIDs are deliberately excluded.
#[derive(Serialize)]
pub struct Status {
    state: &'static str,
    age_ms: Option<u64>,
    network_count: Option<usize>,
}

impl Scanner {
    pub fn status(&self) -> Status {
        let state = if !self.available {
            if self.last_scan.is_some() {
                "TIMED_OUT"
            } else {
                "UNAVAILABLE"
            }
        } else if self.failed {
            "FAILED"
        } else if self.last_scan.is_some() {
            "OK"
        } else {
            "NOT_SCANNED"
        };
        Status {
            state,
            age_ms: self.last_scan.map(|at| at.elapsed().as_millis()),
            network_count: if state == "OK" {
                Some(self.networks.len())
            } else {
                None
            },
        }
    }

    pub const fn new(available: bool) -> Self {
        Self {
            networks: Vec::new(),
            last_scan: None,
            available,
            failed: false,
        }
    }

    /// Return a cached result during the cooldown; after a driver timeout,
    /// require a new setup session rather than starting an overlapping scan.
    pub async fn refresh(
        &mut self,
        controller: &mut WifiController<'static>,
    ) -> Result<&[Network], &'static str> {
        if !self.available {
            return Err("scan_unavailable");
        }
        if self
            .last_scan
            .is_some_and(|last| last.elapsed() < Duration::from_millis(cfg::SETUP_SCAN_COOLDOWN_MS))
        {
            return if self.failed {
                Err("scan_failed")
            } else {
                Ok(self.networks.as_slice())
            };
        }
        let config = ScanConfig::default()
            .with_max(cfg::SETUP_SCAN_MAX_RESULTS)
            .with_show_hidden(false);
        let result = with_timeout(
            Duration::from_millis(cfg::SETUP_SCAN_TIMEOUT_MS),
            controller.scan_with_config_async(config),
        )
        .await;
        self.last_scan = Some(Instant::now());
        let access_points = match result {
            Ok(Ok(points)) => points,
            Ok(Err(_)) => {
                self.failed = true;
                esp_println::println!("Wi-Fi setup scan failed");
                return Err("scan_failed");
            }
            Err(_) => {
                self.available = false;
                esp_println::println!("Wi-Fi setup scan timed out");
                return Err("scan_timeout");
            }
        };
        self.networks.clear();
        self.failed = false;
        for ap in access_points {
            let security = match ap.auth_method {
                Some(AuthMethod::Wpa2Personal) => Security::Wpa2,
                Some(AuthMethod::WpaWpa2Personal) => Security::WpaMixed,
                Some(AuthMethod::Wpa2Wpa3Personal) => Security::Wpa2Wpa3,
                Some(AuthMethod::None) => Security::Open,
                _ => Security::Unsupported,
            };
            if let Some(network) = Network::new(ap.ssid.as_str(), ap.signal_strength, security) {
                insert(&mut self.networks, network);
            }
        }
        Ok(self.networks.as_slice())
    }
}
