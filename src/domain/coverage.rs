//! Reactive serpentine sweep inspired by Choset & Pignon (1997).
//! Not full boustrophedon cellular decomposition or a complete coverage planner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Sweep,
    TurnOut,
    Shift,
    TurnIn,
    Settle,
    Finished,
    Fault,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Forward,
    Right,
    Left,
    Stop,
    Finished(&'static str),
    Fault(&'static str),
}

#[derive(Clone, Copy)]
pub struct Config {
    pub right_yaw_sign: f32,
    pub wall_mm: u32,
    pub hard_stop_mm: u32,
    pub tolerance_deg: f32,
    pub max_heading_error_deg: f32,
    pub shift_ms: u64,
    pub settle_ms: u64,
    pub turn_timeout_ms: u64,
    pub sweep_timeout_ms: u64,
    pub session_ms: u64,
}

pub fn wrap(angle: f32) -> f32 {
    let mut value = (angle + 180.0) % 360.0;
    if value < 0.0 {
        value += 360.0;
    }
    value - 180.0
}

pub struct Planner {
    cfg: Config,
    phase: Phase,
    next: Phase,
    began: u64,
    entered: u64,
    lane_yaw: f32,
    target: f32,
    right: bool,
    terminal: Option<Action>,
}

impl Planner {
    pub fn new(cfg: Config, now: u64, yaw: f32) -> Self {
        Self {
            cfg,
            phase: Phase::Settle,
            next: Phase::Sweep,
            began: now,
            entered: now,
            lane_yaw: yaw,
            target: yaw,
            right: true,
            terminal: None,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Relocation invalidates the old geometric target and shift progress.
    /// Keep the session deadline and alternating turn parity; rebuild a lane
    /// from the current heading, with a fresh settle interval.
    pub fn restart_after_pickup(&mut self, now: u64, yaw: f32) {
        self.phase = Phase::Settle;
        self.next = Phase::Sweep;
        self.entered = now;
        self.lane_yaw = yaw;
        self.target = yaw;
    }

    fn terminal(&mut self, action: Action) -> Action {
        self.phase = if matches!(action, Action::Fault(_)) {
            Phase::Fault
        } else {
            Phase::Finished
        };
        self.terminal = Some(action);
        action
    }

    fn settle(&mut self, now: u64, next: Phase) -> Action {
        self.phase = Phase::Settle;
        self.next = next;
        self.entered = now;
        Action::Stop
    }

    pub fn step(&mut self, now: u64, range: Option<u32>, yaw: Option<f32>) -> Action {
        if let Some(action) = self.terminal {
            return action;
        }
        let (Some(range), Some(yaw)) = (range, yaw.filter(|y| y.is_finite())) else {
            return self.terminal(Action::Fault("SENSOR_UNAVAILABLE"));
        };
        if range < self.cfg.hard_stop_mm {
            return self.terminal(Action::Fault("OBSTACLE_TOO_CLOSE"));
        }
        if now.saturating_sub(self.began) >= self.cfg.session_ms {
            return self.terminal(Action::Finished("SESSION_LIMIT"));
        }
        let elapsed = now.saturating_sub(self.entered);
        let sign = if self.right {
            self.cfg.right_yaw_sign
        } else {
            -self.cfg.right_yaw_sign
        };
        match self.phase {
            Phase::Settle => {
                if elapsed >= self.cfg.settle_ms {
                    self.phase = self.next;
                    self.entered = now;
                    // Capture actual heading AFTER coast before first quarter-turn.
                    if self.phase == Phase::TurnOut {
                        self.lane_yaw = yaw;
                        self.target = wrap(yaw + sign * 90.0);
                    }
                    if self.phase == Phase::TurnIn {
                        self.target = wrap(self.lane_yaw + sign * 180.0);
                    }
                }
                Action::Stop
            }
            Phase::Sweep => {
                if range <= self.cfg.wall_mm {
                    self.settle(now, Phase::TurnOut)
                } else if elapsed >= self.cfg.sweep_timeout_ms {
                    self.terminal(Action::Finished("SWEEP_LIMIT"))
                } else if wrap(yaw - self.lane_yaw).abs() > self.cfg.max_heading_error_deg {
                    self.terminal(Action::Fault("HEADING_DRIFT"))
                } else {
                    Action::Forward
                }
            }
            Phase::TurnOut | Phase::TurnIn => {
                let error = wrap(self.target - yaw);
                if error.abs() <= self.cfg.tolerance_deg {
                    if self.phase == Phase::TurnOut {
                        self.settle(now, Phase::Shift)
                    } else {
                        self.lane_yaw = self.target;
                        self.right = !self.right;
                        self.settle(now, Phase::Sweep)
                    }
                } else if elapsed >= self.cfg.turn_timeout_ms || error * sign < 0.0 {
                    self.terminal(Action::Fault("TURN_TIMEOUT_OR_OVERSHOOT"))
                } else if self.right {
                    Action::Right
                } else {
                    Action::Left
                }
            }
            Phase::Shift => {
                if range <= self.cfg.wall_mm {
                    self.terminal(Action::Finished("SHIFT_BLOCKED"))
                } else if wrap(yaw - self.target).abs() > self.cfg.max_heading_error_deg {
                    self.terminal(Action::Fault("HEADING_DRIFT"))
                } else if elapsed >= self.cfg.shift_ms {
                    self.settle(now, Phase::TurnIn)
                } else {
                    Action::Forward
                }
            }
            Phase::Finished | Phase::Fault => Action::Stop,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cfg() -> Config {
        Config {
            right_yaw_sign: -1.0,
            wall_mm: 250,
            hard_stop_mm: 120,
            tolerance_deg: 8.0,
            max_heading_error_deg: 25.0,
            shift_ms: 600,
            settle_ms: 650,
            turn_timeout_ms: 4000,
            sweep_timeout_ms: 15000,
            session_ms: 60000,
        }
    }
    #[test]
    fn right_then_left_serpentine() {
        let mut p = Planner::new(cfg(), 0, 0.0);
        let mut step = |t, r, y| p.step(t, Some(r), Some(y));
        assert_eq!(step(650, 1000, 0.0), Action::Stop);
        assert_eq!(step(670, 1000, 0.0), Action::Forward);
        assert_eq!(step(1000, 250, 0.0), Action::Stop);
        assert_eq!(step(1650, 250, 0.0), Action::Stop);
        assert_eq!(step(1670, 300, -10.0), Action::Right);
        assert_eq!(step(2000, 1000, -90.0), Action::Stop);
        assert_eq!(step(2650, 1000, -90.0), Action::Stop);
        assert_eq!(step(2670, 1000, -90.0), Action::Forward);
        assert_eq!(step(3250, 1000, -90.0), Action::Stop);
        assert_eq!(step(3900, 1000, -90.0), Action::Stop);
        assert_eq!(step(3920, 1000, -100.0), Action::Right);
        assert_eq!(step(4300, 1000, -179.0), Action::Stop);
        assert_eq!(step(4950, 1000, -179.0), Action::Stop);
        assert_eq!(step(4970, 1000, -179.0), Action::Forward);
        assert_eq!(step(5000, 250, -179.0), Action::Stop);
        assert_eq!(step(5650, 250, -179.0), Action::Stop);
        assert_eq!(step(5670, 1000, -170.0), Action::Left);
    }
    #[test]
    fn missing_range_and_close_obstacle_latch() {
        let mut p = Planner::new(cfg(), 0, 0.0);
        assert_eq!(
            p.step(1, None, Some(0.0)),
            Action::Fault("SENSOR_UNAVAILABLE")
        );
        assert_eq!(
            p.step(2, Some(1000), Some(0.0)),
            Action::Fault("SENSOR_UNAVAILABLE")
        );
        let mut p = Planner::new(cfg(), 0, 0.0);
        assert_eq!(
            p.step(1, Some(99), Some(0.0)),
            Action::Fault("OBSTACLE_TOO_CLOSE")
        );
    }
    #[test]
    fn blocked_shift_and_turn_timeout() {
        let mut p = Planner::new(cfg(), 0, 0.0);
        let _ = p.step(650, Some(250), Some(0.0));
        let _ = p.step(670, Some(250), Some(0.0));
        let _ = p.step(1320, Some(250), Some(0.0));
        assert_eq!(
            p.step(5320, Some(250), Some(0.0)),
            Action::Fault("TURN_TIMEOUT_OR_OVERSHOOT")
        );
        let mut p = Planner::new(cfg(), 0, 0.0);
        let _ = p.step(650, Some(250), Some(0.0));
        let _ = p.step(670, Some(250), Some(0.0));
        let _ = p.step(1320, Some(250), Some(0.0));
        let _ = p.step(1400, Some(1000), Some(-90.0));
        let _ = p.step(2050, Some(250), Some(-90.0));
        assert_eq!(
            p.step(2070, Some(250), Some(-90.0)),
            Action::Finished("SHIFT_BLOCKED")
        );
    }
    #[test]
    fn pickup_restarts_lane_without_extending_session() {
        let mut p = Planner::new(cfg(), 0, 0.0);
        let _ = p.step(650, Some(1000), Some(0.0));
        let _ = p.step(670, Some(250), Some(0.0));
        p.restart_after_pickup(10000, 45.0);
        assert_eq!(p.step(10001, Some(1000), Some(45.0)), Action::Stop);
        assert_eq!(p.step(10650, Some(1000), Some(45.0)), Action::Stop);
        assert_eq!(p.step(10670, Some(1000), Some(45.0)), Action::Forward);
        assert_eq!(
            p.step(60000, Some(1000), Some(45.0)),
            Action::Finished("SESSION_LIMIT")
        );
    }
    #[test]
    fn heading_wrap_and_session_limit() {
        assert_eq!(wrap(270.0), -90.0);
        assert_eq!(wrap(-270.0), 90.0);
        let mut p = Planner::new(cfg(), 0, 0.0);
        assert_eq!(
            p.step(60000, Some(1000), Some(0.0)),
            Action::Finished("SESSION_LIMIT")
        );
    }
}
