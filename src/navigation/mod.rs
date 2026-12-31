//! Dedicated Embassy navigation task. The planner has no network or GPIO
//! access. Actuators independently enforce expiring output leases.
use crate::{actuators::control, config::navigation as cfg};
use core::{
    cell::RefCell,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};
use dcleaning::coverage::{Action, Config, Phase, Planner};
use dcleaning::domain::steering::{MAX_STEER_DUTY, MIN_DUTY};
use embassy_sync::blocking_mutex::{raw::CriticalSectionRawMutex, Mutex};
use embassy_time::{Duration, Instant, Ticker};
use serde::Serialize;

static REQUESTED: AtomicBool = AtomicBool::new(false);
static PAUSED: AtomicBool = AtomicBool::new(false);
static OPERATOR_PAUSED: AtomicBool = AtomicBool::new(false);
static RESUME_REQUEST: AtomicBool = AtomicBool::new(false);
static TASK_RUNNING: AtomicBool = AtomicBool::new(false);
static RUN_ID: AtomicU32 = AtomicU32::new(0);
static HEARTBEAT: Mutex<CriticalSectionRawMutex, RefCell<Option<Instant>>> =
    Mutex::new(RefCell::new(None));
static REPORT: Mutex<CriticalSectionRawMutex, RefCell<Snapshot>> =
    Mutex::new(RefCell::new(Snapshot {
        state: "IDLE",
        reason: "NOT_STARTED",
        enabled: cfg::ENABLED,
        paused_from: None,
    }));

#[derive(Clone, Copy, Serialize)]
pub struct Snapshot {
    pub state: &'static str,
    pub reason: &'static str,
    pub enabled: bool,
    pub paused_from: Option<&'static str>,
}
pub fn snapshot() -> Snapshot {
    REPORT.lock(|cell| *cell.borrow())
}
fn report(state: &'static str, reason: &'static str) {
    REPORT.lock(|cell| {
        *cell.borrow_mut() = Snapshot {
            state,
            reason,
            enabled: cfg::ENABLED,
            paused_from: None,
        }
    });
}
pub fn active() -> bool {
    REQUESTED.load(Ordering::Acquire)
}
pub fn paused() -> bool {
    active() && PAUSED.load(Ordering::Acquire)
}
pub fn operator_paused() -> bool {
    paused() && OPERATOR_PAUSED.load(Ordering::Acquire)
}

/// A deliberate pause never auto-resumes through the wheel-contact policy.
pub fn operator_pause() -> bool {
    if !active() {
        return false;
    }
    OPERATOR_PAUSED.store(true, Ordering::Release);
    RESUME_REQUEST.store(false, Ordering::Release);
    pause("OPERATOR_PAUSE");
    true
}

fn pause(reason: &'static str) {
    if !PAUSED.swap(true, Ordering::AcqRel) {
        RESUME_REQUEST.store(false, Ordering::Release);
        control::stop();
        REPORT.lock(|cell| {
            let mut r = cell.borrow_mut();
            r.paused_from = Some(r.state);
            r.state = "PAUSED";
            r.reason = reason;
        });
    } else {
        REPORT.lock(|cell| cell.borrow_mut().reason = reason);
    }
}

pub fn resume_ready() -> bool {
    let sample = crate::sensors::snapshot();
    paused()
        && allowed()
        && !crate::lift::blocked()
        && control::outputs_disabled()
        && sample.distance_mm.is_some_and(|v| v >= cfg::HARD_STOP_MM)
        && sample.yaw_deg.is_some_and(f32::is_finite)
        && sample
            .battery_v
            .is_some_and(|v| v.is_finite() && v >= cfg::MIN_PACK_V)
}
pub fn resume() -> bool {
    if !resume_ready() {
        return false;
    }
    RESUME_REQUEST.store(true, Ordering::Release);
    true
}
/// Called by the live MQTT session; no network calls from the planner.
pub fn heartbeat() {
    HEARTBEAT.lock(|cell| *cell.borrow_mut() = Some(Instant::now()));
}
fn broker_fresh() -> bool {
    HEARTBEAT.lock(|cell| {
        (*cell.borrow()).is_some_and(|at| at.elapsed().as_millis() < cfg::BROKER_HEARTBEAT_MS)
    })
}
fn allowed() -> bool {
    cfg::ENABLED
        && !crate::network::provision::ACTIVE.load(Ordering::Acquire)
        && !crate::ota::INDICATOR_ACTIVE.load(Ordering::Acquire)
        && !control::faulted()
        && broker_fresh()
}
fn valid_config() -> bool {
    let max = crate::config::actuators::MAX_DUTY_PERCENT.min(MAX_STEER_DUTY);
    matches!(cfg::LEFT_POLARITY, -1 | 1)
        && matches!(cfg::RIGHT_POLARITY, -1 | 1)
        && (cfg::RIGHT_YAW_SIGN == -1.0 || cfg::RIGHT_YAW_SIGN == 1.0)
        && cfg::FORWARD_DUTY >= MIN_DUTY as i8
        && cfg::FORWARD_DUTY as u8 <= max
        && cfg::TURN_DUTY >= MIN_DUTY as i8
        && cfg::TURN_DUTY as u8 <= max
        && cfg::WALL_MM > cfg::HARD_STOP_MM
        && cfg::SETTLE_MS > crate::config::actuators::BETWEEN_RUNS_MS
        && cfg::LEASE_MS as u64 > cfg::TICK_MS
        && cfg::LEASE_MS <= crate::config::actuators::MAX_LEASE_MS
}
pub fn ready() -> bool {
    let sample = crate::sensors::snapshot();
    TASK_RUNNING.load(Ordering::Acquire)
        && allowed()
        && valid_config()
        && !active()
        && !crate::lift::blocked()
        && control::outputs_disabled()
        && sample.distance_mm.is_some_and(|v| v >= cfg::HARD_STOP_MM)
        && sample.yaw_deg.is_some_and(f32::is_finite)
        && sample
            .battery_v
            .is_some_and(|v| v.is_finite() && v >= cfg::MIN_PACK_V)
}
/// Read-only explanation of a cleaning readiness snapshot. No new state,
/// authorization, leases, interlock overrides, or fault resets.
pub fn readiness_reason() -> &'static str {
    if ready() {
        return "READY";
    }
    if !TASK_RUNNING.load(Ordering::Acquire) {
        return "NAVIGATION_TASK_NOT_RUNNING";
    }
    if !cfg::ENABLED {
        return "NAVIGATION_DISABLED";
    }
    if crate::network::provision::ACTIVE.load(Ordering::Acquire) {
        return "PROVISIONING_ACTIVE";
    }
    if crate::ota::INDICATOR_ACTIVE.load(Ordering::Acquire) {
        return "OTA_BLOCKED";
    }
    if control::faulted() {
        return "ACTUATOR_FAULT";
    }
    if !broker_fresh() {
        return "BROKER_STALE";
    }
    if !valid_config() {
        return "INVALID_NAVIGATION_CONFIG";
    }
    if active() {
        return "NAVIGATION_BUSY";
    }
    if crate::lift::blocked() {
        return "LIFT_BLOCKED";
    }
    if !control::outputs_disabled() {
        return "OUTPUTS_NOT_DISABLED";
    }
    let sample = crate::sensors::snapshot();
    if !sample.distance_mm.is_some_and(|v| v >= cfg::HARD_STOP_MM) {
        return "RANGE_UNAVAILABLE_OR_CLOSE";
    }
    if !sample.yaw_deg.is_some_and(f32::is_finite) {
        return "YAW_UNAVAILABLE";
    }
    if !sample
        .battery_v
        .is_some_and(|v| v.is_finite() && v >= cfg::MIN_PACK_V)
    {
        return "BATTERY_UNAVAILABLE_OR_LOW";
    }
    // Checks may have changed while taking the diagnostic snapshot.
    "READINESS_CHANGED_RECHECK"
}
pub fn start() -> bool {
    if !ready() {
        return false;
    }
    PAUSED.store(false, Ordering::Release);
    OPERATOR_PAUSED.store(false, Ordering::Release);
    RESUME_REQUEST.store(false, Ordering::Release);
    report("STARTING", "SUPERVISED_TEST");
    RUN_ID.fetch_add(1, Ordering::AcqRel);
    REQUESTED.store(true, Ordering::Release);
    true
}
pub fn stop() {
    if REQUESTED.swap(false, Ordering::AcqRel) {
        PAUSED.store(false, Ordering::Release);
        OPERATOR_PAUSED.store(false, Ordering::Release);
        RESUME_REQUEST.store(false, Ordering::Release);
        control::stop();
        report("STOPPED", "STOP_REQUEST");
    }
}
fn finish(state: &'static str, reason: &'static str) {
    REQUESTED.store(false, Ordering::Release);
    PAUSED.store(false, Ordering::Release);
    OPERATOR_PAUSED.store(false, Ordering::Release);
    RESUME_REQUEST.store(false, Ordering::Release);
    control::stop();
    report(state, reason);
}
fn planner_config() -> Config {
    Config {
        right_yaw_sign: cfg::RIGHT_YAW_SIGN,
        wall_mm: cfg::WALL_MM,
        hard_stop_mm: cfg::HARD_STOP_MM,
        tolerance_deg: cfg::TURN_TOLERANCE_DEG,
        max_heading_error_deg: cfg::MAX_HEADING_ERROR_DEG,
        shift_ms: cfg::SHIFT_MS,
        settle_ms: cfg::SETTLE_MS,
        turn_timeout_ms: cfg::TURN_TIMEOUT_MS,
        sweep_timeout_ms: cfg::SWEEP_TIMEOUT_MS,
        session_ms: cfg::SESSION_MS,
    }
}

#[embassy_executor::task]
pub async fn run() {
    TASK_RUNNING.store(true, Ordering::Release);
    let mut local_id = 0;
    let mut started = Instant::now();
    let mut planner: Option<Planner> = None;
    let mut driving = false;
    let mut ticker = Ticker::every(Duration::from_millis(cfg::TICK_MS));
    loop {
        let id = RUN_ID.load(Ordering::Acquire);
        if id != local_id {
            local_id = id;
            started = Instant::now();
            planner = None;
            driving = false;
        }
        if !active() {
            planner = None;
            driving = false;
        } else if !allowed() {
            finish("FAULT", "INTERLOCK_OR_LINK_LOST");
        } else if started.elapsed().as_millis() >= cfg::SESSION_MS {
            finish("FINISHED", "SESSION_LIMIT");
        } else if crate::lift::blocked() {
            RESUME_REQUEST.store(false, Ordering::Release);
            pause(crate::lift::snapshot().reason);
            driving = false;
        } else if paused() {
            let lift = crate::lift::snapshot();
            let auto =
                !operator_paused() && lift.auto_resume && lift.contacts_grounded == Some(true);
            if resume_ready() && (RESUME_REQUEST.swap(false, Ordering::AcqRel) || auto) {
                if let Some(yaw) = crate::sensors::snapshot().yaw_deg.filter(|v| v.is_finite()) {
                    let now = Instant::now().as_millis();
                    if let Some(p) = planner.as_mut() {
                        p.restart_after_pickup(now, yaw);
                    } else {
                        planner = Some(Planner::new(planner_config(), now, yaw));
                    }
                    control::stop();
                    PAUSED.store(false, Ordering::Release);
                    OPERATOR_PAUSED.store(false, Ordering::Release);
                    driving = false;
                    report("SETTLE", "RESTART_AFTER_PAUSE");
                }
            } else {
                if !operator_paused() {
                    pause("WAITING_FOR_RESUME");
                }
                // A deliberate pause stopped the lease outside the planner.
                driving = false;
            }
        } else {
            let sample = crate::sensors::snapshot();
            if !sample
                .battery_v
                .is_some_and(|v| v.is_finite() && v >= cfg::MIN_PACK_V)
            {
                finish("FAULT", "BATTERY_UNAVAILABLE_OR_LOW");
            } else if let Some(yaw) = sample.yaw_deg.filter(|v| v.is_finite()) {
                let now = Instant::now().as_millis();
                if planner.is_none() {
                    control::stop();
                    planner = Some(Planner::new(planner_config(), now, yaw));
                }
                if let Some(p) = planner.as_mut() {
                    let action = p.step(now, sample.distance_mm, Some(yaw));
                    match action {
                        Action::Stop => {
                            if driving {
                                control::stop();
                                driving = false;
                            }
                        }
                        Action::Finished(reason) => finish("FINISHED", reason),
                        Action::Fault(reason) => finish("FAULT", reason),
                        Action::Forward | Action::Right | Action::Left => {
                            let (left, right) = match action {
                                Action::Forward => (cfg::FORWARD_DUTY, cfg::FORWARD_DUTY),
                                Action::Right => (cfg::TURN_DUTY, -cfg::TURN_DUTY),
                                Action::Left => (-cfg::TURN_DUTY, cfg::TURN_DUTY),
                                _ => (0, 0),
                            };
                            if control::navigation_drive(
                                left * cfg::LEFT_POLARITY,
                                right * cfg::RIGHT_POLARITY,
                                cfg::BLOWER_ENABLED,
                                cfg::LEASE_MS,
                            ) {
                                driving = true;
                            } else {
                                finish("FAULT", "ACTUATOR_LEASE_REJECTED");
                            }
                        }
                    }
                    if active() {
                        report(
                            match p.phase() {
                                Phase::Sweep => "SWEEP",
                                Phase::TurnOut => "TURN_OUT",
                                Phase::Shift => "SHIFT",
                                Phase::TurnIn => "TURN_IN",
                                Phase::Settle => "SETTLE",
                                Phase::Finished => "FINISHED",
                                Phase::Fault => "FAULT",
                            },
                            "SUPERVISED_TEST",
                        );
                    }
                }
            } else {
                finish("FAULT", "YAW_UNAVAILABLE");
            }
        }
        ticker.next().await;
    }
}
