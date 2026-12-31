//! Hardware-independent firmware logic, also compilable on a host.
#![no_std]

pub mod application;
pub mod domain;
pub mod fsm;

// Preserve library imports used by the target tasks and existing host tests.
pub use domain::{coverage, ota_protocol, sensor_math, wifi_credentials, wifi_scan};
pub use fsm::{actuator_fsm, drive_fsm, led_fsm, lift_fsm, mqtt_fsm, wifi_fsm};
