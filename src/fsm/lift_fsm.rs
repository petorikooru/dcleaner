//! Pure lift/tilt interlock. Contact switches are authoritative for wheel
//! contact; an IMU alone only detects suspicious motion/orientation.
use crate::sensor_math::{ImuSample, STANDARD_GRAVITY};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Initial,
    WheelDrop,
    ImuUnavailable,
    TiltOrShock,
    Settling,
    Level,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    pub blocked: bool,
    pub reason: Reason,
    stable_since: Option<u64>,
}

impl State {
    pub const fn new() -> Self {
        Self {
            blocked: true,
            reason: Reason::Initial,
            stable_since: None,
        }
    }

    pub fn update(
        &mut self,
        now: u64,
        contact: bool,
        imu: Option<ImuSample>,
        up_sign: f32,
        stable_ms: u64,
    ) {
        let unsafe_reason = if !contact {
            Some(Reason::WheelDrop)
        } else if imu.is_none() || (up_sign != -1.0 && up_sign != 1.0) {
            Some(Reason::ImuUnavailable)
        } else if !imu.is_some_and(|sample| safe_motion(sample, up_sign)) {
            Some(Reason::TiltOrShock)
        } else {
            None
        };

        if let Some(reason) = unsafe_reason {
            self.blocked = true;
            self.reason = reason;
            self.stable_since = None;
        } else if self.blocked {
            if imu.is_some_and(|sample| still_level(sample, up_sign)) {
                let since = *self.stable_since.get_or_insert(now);
                if now.saturating_sub(since) >= stable_ms {
                    self.blocked = false;
                    self.reason = Reason::Level;
                } else {
                    self.reason = Reason::Settling;
                }
            } else {
                self.stable_since = None;
                self.reason = Reason::Settling;
            }
        } else {
            self.reason = Reason::Level;
        }
    }
}

fn motion(sample: ImuSample, up_sign: f32, min_g: f32, max_g: f32, sin_sq: f32) -> bool {
    let [x, y, z] = sample.accel_mps2;
    let norm = x * x + y * y + z * z;
    let g = STANDARD_GRAVITY;
    sample
        .accel_mps2
        .iter()
        .chain(sample.gyro_dps.iter())
        .all(|v| v.is_finite())
        && z * up_sign > 0.0
        && norm >= (min_g * g) * (min_g * g)
        && norm <= (max_g * g) * (max_g * g)
        && x * x + y * y <= norm * sin_sq
}

fn safe_motion(sample: ImuSample, up_sign: f32) -> bool {
    // Experimental 20° tilt and 0.75–1.25g magnitude limits.
    // Rotation around vertical Z is normal while cleaning.
    motion(sample, up_sign, 0.75, 1.25, 0.117)
        && sample.gyro_dps[0].abs() < 45.0
        && sample.gyro_dps[1].abs() < 45.0
}
fn still_level(sample: ImuSample, up_sign: f32) -> bool {
    // Tighter hysteresis (10°) and stationary gyro for rearming.
    motion(sample, up_sign, 0.9, 1.1, 0.0302) && sample.gyro_dps.iter().all(|v| v.abs() < 5.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn level() -> ImuSample {
        ImuSample {
            accel_mps2: [0.0, 0.0, STANDARD_GRAVITY],
            gyro_dps: [0.0; 3],
        }
    }
    #[test]
    fn contact_loss_is_immediate_and_recovery_requires_stability() {
        let mut s = State::new();
        s.update(0, true, Some(level()), 1.0, 1000);
        s.update(1000, true, Some(level()), 1.0, 1000);
        assert!(!s.blocked);
        s.update(1001, false, Some(level()), 1.0, 1000);
        assert!(s.blocked);
        assert_eq!(s.reason, Reason::WheelDrop);
        s.update(1100, true, Some(level()), 1.0, 1000);
        s.update(2099, true, Some(level()), 1.0, 1000);
        assert!(s.blocked);
        s.update(2100, true, Some(level()), 1.0, 1000);
        assert!(!s.blocked);
    }
    #[test]
    fn tilt_missing_imu_and_freefall_block_but_yaw_rotation_does_not() {
        let mut s = State::new();
        s.update(0, true, Some(level()), 1.0, 1000);
        s.update(1000, true, Some(level()), 1.0, 1000);
        let mut sample = level();
        sample.gyro_dps[2] = 90.0;
        s.update(1001, true, Some(sample), 1.0, 1000);
        assert!(!s.blocked);
        sample.accel_mps2 = [STANDARD_GRAVITY, 0.0, 0.0];
        s.update(1002, true, Some(sample), 1.0, 1000);
        assert!(s.blocked);
        s.update(1003, true, None, 1.0, 1000);
        assert_eq!(s.reason, Reason::ImuUnavailable);
        sample.accel_mps2 = [0.0; 3];
        s.update(1004, true, Some(sample), 1.0, 1000);
        assert_eq!(s.reason, Reason::TiltOrShock);
    }
}
