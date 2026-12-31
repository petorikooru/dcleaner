//! System supervisor: combines independent health reports into a steady RGB
//! indicator. OTA confirmation remains based on the existing core health.
use crate::{
    config::system as cfg,
    sensors::{self, SensorHealth},
};
use core::sync::atomic::Ordering;
use dcleaning::led_fsm::{select_indicator, Indicator};
use embassy_futures::select::{select3, Either3};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::{with_timeout, Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Starting,
    Operational,
    Degraded,
}

pub static LED_HEALTH: Signal<CriticalSectionRawMutex, Health> = Signal::new();
pub static WIFI_HEALTH: Signal<CriticalSectionRawMutex, Health> = Signal::new();
pub static MQTT_HEALTH: Signal<CriticalSectionRawMutex, Health> = Signal::new();
pub static LED_INDICATOR: Signal<CriticalSectionRawMutex, Indicator> = Signal::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SystemState {
    Initialization,
    Operational,
    Degraded,
}

pub async fn run() -> ! {
    let mut state = SystemState::Initialization;
    let mut led = None;
    let mut wifi = None;
    let mut mqtt = None;
    let started = Instant::now();
    let mut indicator = Indicator::Boot;
    loop {
        match with_timeout(
            Duration::from_millis(cfg::INDICATOR_POLL_MS),
            select3(LED_HEALTH.wait(), WIFI_HEALTH.wait(), MQTT_HEALTH.wait()),
        )
        .await
        {
            Ok(Either3::First(health)) => led = Some(health),
            Ok(Either3::Second(health)) => wifi = Some(health),
            Ok(Either3::Third(health)) => mqtt = Some(health),
            Err(_) => {}
        }
        let next = match (led, wifi, mqtt) {
            (Some(Health::Operational), Some(Health::Operational), Some(Health::Operational)) => {
                SystemState::Operational
            }
            (Some(Health::Degraded), _, _)
            | (_, Some(Health::Degraded), _)
            | (_, _, Some(Health::Degraded)) => SystemState::Degraded,
            _ => SystemState::Initialization,
        };
        if next == SystemState::Operational && state != next {
            crate::ota::SYSTEM_HEALTHY.signal(());
        }
        if state != next {
            esp_println::println!("System: {:?} -> {:?}", state, next);
            state = next;
        }
        let sensor_health = sensors::health();
        let sensor_fault = sensor_health == SensorHealth::Fault
            || (sensor_health == SensorHealth::Waiting
                && Instant::now().duration_since(started)
                    >= Duration::from_millis(cfg::SENSOR_STARTUP_GRACE_MS));
        let desired = if crate::network::provision::ACTIVE.load(Ordering::Acquire)
            && !crate::actuators::control::faulted()
            && !crate::ota::INDICATOR_FAULT.load(Ordering::Acquire)
        {
            Indicator::Provisioning
        } else {
            select_indicator(
                state == SystemState::Degraded
                    || crate::ota::INDICATOR_FAULT.load(Ordering::Acquire)
                    || crate::actuators::control::faulted(),
                state == SystemState::Operational,
                crate::ota::INDICATOR_ACTIVE.load(Ordering::Acquire),
                sensor_fault,
                sensor_health == SensorHealth::Healthy,
            )
        };
        if desired != indicator {
            indicator = desired;
            LED_INDICATOR.signal(desired);
            esp_println::println!("Indicator: {:?}", desired);
        }
    }
}
