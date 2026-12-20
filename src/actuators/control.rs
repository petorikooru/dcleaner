//! Bounded latest-command mailbox. A lease is never renewed implicitly.
//! Only the application admission layer can issue a new lease.
use core::{cell::RefCell, sync::atomic::Ordering};
use serde::Serialize;
use embassy_sync::blocking_mutex::{raw::CriticalSectionRawMutex, Mutex};
use embassy_time::{Duration, Instant};
use dcleaning::actuator_fsm::{duty_pair, State};
use crate::config::actuators as cfg;

#[derive(Clone, Copy)]
pub struct Lease {
    pub left: i8,
    pub right: i8,
    pub blower: bool,
    pub expires: Instant,
    navigation: bool,
    /// Started from the setup-AP diagnostics page; exempt from the lift interlock.
    setup: bool,
}

struct Control {
    lease: Option<Lease>,
    motor: State,
    blower: State,
    last_stop: Option<Instant>,
}

static CONTROL: Mutex<CriticalSectionRawMutex, RefCell<Control>> =
    Mutex::new(RefCell::new(Control {
        lease: None,
        motor: State::Starting,
        blower: State::Starting,
        last_stop: None,
    }));

pub fn stop() {
    CONTROL.lock(|cell| {
        let mut c = cell.borrow_mut();
        c.lease = None;
        c.last_stop = Some(Instant::now());
    });
}

/// Commanded output disable, not proof of zero physical velocity.
pub fn outputs_disabled() -> bool {
    CONTROL.lock(|cell| {
        let c = cell.borrow();
        c.lease.is_none() && matches!(c.motor, State::Idle | State::Fault)
            && matches!(c.blower, State::Idle | State::Fault)
    })
}

pub fn faulted() -> bool {
    CONTROL.lock(|cell| {
        let c = cell.borrow();
        c.motor == State::Fault || c.blower == State::Fault
    })
}

pub fn status(motor: bool, state: State) {
    CONTROL.lock(|cell| {
        let mut c = cell.borrow_mut();
        if motor { c.motor = state; } else { c.blower = state; }
        if state == State::Fault {
            c.lease = None;
            c.last_stop = Some(Instant::now());
        }
    });
}

pub fn current() -> Option<Lease> {
    let blocked = crate::lift::blocked();
    CONTROL.lock(|cell| {
        let mut c = cell.borrow_mut();
        if c.lease.is_some_and(|l| (blocked && !l.setup) || Instant::now() >= l.expires) {
            c.lease = None;
            c.last_stop = Some(Instant::now());
        }
        c.lease
    })
}

pub fn start(left: i8, right: i8, blower: bool, duration: u16) -> bool {
    start_inner(left, right, blower, duration, false)
}

/// Bounded bench pulse from the setup-AP diagnostics page. Only valid while
/// provisioning is active. Ignores BENCH_ENABLED and the lift interlock (a
/// bench test is done with wheels off the floor) but keeps every other limit:
/// duty cap, lease cap, cooldown, fault latch, and no concurrent navigation.
pub fn start_setup(left: i8, right: i8, blower: bool, duration: u16) -> bool {
    crate::network::provision::ACTIVE.load(Ordering::Acquire)
        && start_inner(left, right, blower, duration, true)
}

fn start_inner(left: i8, right: i8, blower: bool, duration: u16, setup: bool) -> bool {
    if (!setup && crate::lift::blocked()) || crate::navigation::active() || crate::ota::INDICATOR_ACTIVE.load(Ordering::Acquire) || !(setup || cfg::BENCH_ENABLED) || duration == 0 || duration > cfg::MAX_LEASE_MS
        || duty_pair(left, cfg::MAX_DUTY_PERCENT).is_none()
        || duty_pair(right, cfg::MAX_DUTY_PERCENT).is_none()
        || (left == 0 && right == 0 && !blower) {
        return false;
    }
    CONTROL.lock(|cell| {
        let mut c = cell.borrow_mut();
        let now = Instant::now();
        if c.lease.is_some() || c.motor != State::Idle || c.blower != State::Idle
            || c.last_stop.is_some_and(|t| now.duration_since(t) < Duration::from_millis(cfg::BETWEEN_RUNS_MS)) {
            return false;
        }
        c.lease = Some(Lease { left, right, blower, expires: now + Duration::from_millis(u64::from(duration)), navigation: false, setup });
        true
    })
}

#[derive(Serialize)]
pub struct Snapshot {
    motor: &'static str,
    blower: &'static str,
    bench_enabled: bool,
}

pub fn snapshot() -> Snapshot {
    fn label(state: State) -> &'static str {
        match state {
            State::Starting => "STARTING",
            State::Idle => "OUTPUT_DISABLED",
            State::Active => "OUTPUT_COMMANDED_ACTIVE",
            State::Fault => "FAULT",
        }
    }
    CONTROL.lock(|cell| {
        let c = cell.borrow();
        Snapshot { motor: label(c.motor), blower: label(c.blower), bench_enabled: cfg::BENCH_ENABLED }
    })
}

/// Only an active navigation task can renew its own unchanged lease. Direction
/// changes require the ordinary stop and cooldown; never alter active PWM.
pub fn navigation_drive(left: i8, right: i8, blower: bool, duration: u16) -> bool {
    if crate::lift::blocked() || !crate::navigation::active() || !crate::config::navigation::ENABLED
        || crate::ota::INDICATOR_ACTIVE.load(Ordering::Acquire)
        || crate::network::provision::ACTIVE.load(Ordering::Acquire)
        || duration == 0 || duration > crate::config::navigation::LEASE_MS
        || duty_pair(left, cfg::MAX_DUTY_PERCENT).is_none()
        || duty_pair(right, cfg::MAX_DUTY_PERCENT).is_none() {
        return false;
    }
    CONTROL.lock(|cell| {
        let mut c = cell.borrow_mut();
        let now = Instant::now();
        if matches!(c.motor, State::Fault | State::Starting) || matches!(c.blower, State::Fault | State::Starting) {
            return false;
        }
        if let Some(lease) = c.lease.as_mut() {
            if !lease.navigation || now >= lease.expires
                || (lease.left, lease.right, lease.blower) != (left, right, blower) {
                return false;
            }
            lease.expires = now + Duration::from_millis(u64::from(duration));
            return true;
        }
        if c.motor != State::Idle || c.blower != State::Idle
            || c.last_stop.is_some_and(|at| now.duration_since(at) < Duration::from_millis(cfg::BETWEEN_RUNS_MS)) {
            return false;
        }
        c.lease = Some(Lease { left, right, blower, navigation: true, setup: false,
            expires: now + Duration::from_millis(u64::from(duration)) });
        true
    })
}
