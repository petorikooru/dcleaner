//! Hardware-independent firmware logic, also compilable on a host.
#![no_std]

pub mod led_fsm;
pub mod wifi_fsm;
pub mod mqtt_fsm;
pub mod application;
pub mod ota_protocol;
pub mod sensor_math;
pub mod actuator_fsm;
pub mod wifi_credentials;
pub mod wifi_scan;
pub mod coverage;
pub mod lift_fsm;
pub mod drive_fsm;
