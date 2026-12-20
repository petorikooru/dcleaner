//! Setup diagnostics. The snapshot only observes existing task snapshots;
//! bench pulses are a separate guarded POST (/api/bench) handled in http.rs.
use core::sync::atomic::Ordering;
use embassy_time::Instant;
use serde::Serialize;
use dcleaning::wifi_credentials::Record;

use super::scan::{Scanner, Status as ScanStatus};
use crate::{actuators::control, ota, sensors};

#[derive(Serialize)]
pub struct Snapshot {
    schema_version: u8,
    firmware_version: &'static str,
    uptime_ms: u64,
    mode: &'static str,
    previous_network_available: bool,
    saved_record_generation: u32,
    mqtt_state: &'static str,
    ota_ready: bool,
    ota_fault: bool,
    outputs_disabled: bool,
    actuator_fault: bool,
    actuators: control::Snapshot,
    navigation: crate::navigation::Snapshot,
    lift: crate::lift::Snapshot,
    scan: ScanStatus,
    sensors: sensors::Diagnostics,
}

pub fn snapshot(record: &Record, scanner: &Scanner) -> Snapshot {
    Snapshot {
        schema_version: 1,
        firmware_version: env!("CARGO_PKG_VERSION"),
        uptime_ms: Instant::now().as_millis(),
        mode: "PROVISIONING",
        previous_network_available: record.confirmed.is_some(),
        saved_record_generation: record.generation,
        // During provisioning the STA is disconnected and MQTT is not spawned.
        mqtt_state: "NOT_RUNNING_IN_SETUP",
        ota_ready: ota::READY.load(Ordering::Acquire),
        ota_fault: ota::INDICATOR_FAULT.load(Ordering::Acquire),
        outputs_disabled: control::outputs_disabled(),
        actuator_fault: control::faulted(),
        actuators: control::snapshot(),
        navigation: crate::navigation::snapshot(),
        lift: crate::lift::snapshot(),
        scan: scanner.status(),
        sensors: sensors::diagnostics(),
    }
}
