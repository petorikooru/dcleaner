//! Local asynchronous motion interlock. No MQTT dependency.
use crate::config::lift as cfg;
use core::cell::RefCell;
use dcleaning::{
    lift_fsm::{Reason, State},
    sensor_math::ImuSample,
};
use embassy_sync::blocking_mutex::{raw::CriticalSectionRawMutex, Mutex};
use embassy_time::{Duration, Instant, Ticker};
use esp_hal::gpio::Input;
use serde::Serialize;

#[derive(Clone, Copy, Serialize)]
pub struct Snapshot {
    pub blocked: bool,
    pub reason: &'static str,
    pub wheel_switches_enabled: bool,
    pub contacts_grounded: Option<bool>,
    pub auto_resume: bool,
}

const INITIAL: Snapshot = Snapshot {
    blocked: true,
    reason: "MONITOR_STARTING",
    wheel_switches_enabled: cfg::WHEEL_SWITCHES_ENABLED,
    contacts_grounded: None,
    auto_resume: !cfg::TEST_DISABLE_IMU_LIFT_INTERLOCK
        && cfg::WHEEL_SWITCHES_ENABLED
        && cfg::AUTO_RESUME_WITH_SWITCHES,
};
static REPORT: Mutex<CriticalSectionRawMutex, RefCell<(Snapshot, Option<Instant>)>> =
    Mutex::new(RefCell::new((INITIAL, None)));

pub fn snapshot() -> Snapshot {
    REPORT.lock(|cell| {
        let (mut report, at) = *cell.borrow();
        if at.is_none_or(|at| at.elapsed().as_millis() > cfg::MONITOR_MAX_AGE_MS) {
            report.blocked = true;
            report.reason = "MONITOR_UNAVAILABLE";
            report.contacts_grounded = None;
        }
        report
    })
}

pub fn blocked() -> bool {
    snapshot().blocked
}

#[embassy_executor::task]
pub async fn run(switches: Option<(Input<'static>, Input<'static>)>) {
    let mut state = State::new();
    let mut last_effective_blocked = true;
    let mut last_tick = Instant::now();
    let mut ticker = Ticker::every(Duration::from_millis(cfg::POLL_MS));
    loop {
        if last_tick.elapsed().as_millis() > cfg::MONITOR_MAX_AGE_MS {
            state = State::new();
        }
        last_tick = Instant::now();
        // Both contacts closed to GND when supported by floor; open wire or
        // either wheel dropping reads high. Optional hardware not assumed.
        let grounded = switches
            .as_ref()
            .map(|(left, right)| left.is_low() && right.is_low());
        let sample = crate::sensors::snapshot();
        let imu = sample
            .accel_mps2
            .zip(sample.gyro_dps)
            .map(|(accel_mps2, gyro_dps)| ImuSample {
                accel_mps2,
                gyro_dps,
            });
        state.update(
            Instant::now().as_millis(),
            grounded.unwrap_or(!cfg::WHEEL_SWITCHES_ENABLED),
            imu,
            cfg::UP_SIGN,
            cfg::STABLE_MS,
        );
        let reason = match state.reason {
            Reason::Initial => "MONITOR_STARTING",
            Reason::WheelDrop => "WHEEL_DROP",
            Reason::ImuUnavailable => "IMU_UNAVAILABLE",
            Reason::TiltOrShock => "TILT_OR_SHOCK",
            Reason::Settling => "SETTLING",
            Reason::Level => {
                if grounded == Some(true) {
                    "CONTACTS_GROUNDED"
                } else {
                    "LEVEL_UNVERIFIED"
                }
            }
        };
        // Continue sampling the original FSM. Only the IMU heuristic is
        // excluded from motion admission in this explicitly selected test build.
        // Real configured contact switches and stale monitor checks remain live.
        let (blocked, reason) = if cfg::TEST_DISABLE_IMU_LIFT_INTERLOCK {
            if cfg::WHEEL_SWITCHES_ENABLED && grounded != Some(true) {
                (true, "WHEEL_DROP")
            } else {
                (false, "IMU_LIFT_INTERLOCK_DISABLED")
            }
        } else {
            (state.blocked, reason)
        };
        let report = Snapshot {
            blocked,
            reason,
            contacts_grounded: grounded,
            ..INITIAL
        };
        REPORT.lock(|cell| *cell.borrow_mut() = (report, Some(Instant::now())));
        if blocked && !last_effective_blocked {
            crate::actuators::control::stop();
            esp_println::println!("Lift interlock: {}", reason);
        }
        last_effective_blocked = blocked;
        ticker.next().await;
    }
}
