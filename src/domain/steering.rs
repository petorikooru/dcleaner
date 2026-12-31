//! Manual steering in logical wheel coordinates. Positive rotation is right.
//! Duty is feed-forward, not an estimate of speed. No authority over leases.
const HEADING: (f32,f32,f32) = (0.85, 0.08, 0.10);
const RATE: (f32,f32,f32) = (0.09, 0.04, 0.002);
const TRIM: f32 = 10.0;
const RAMP_PER_FRAME: f32 = 2.0;

#[derive(Default)]
pub struct Steering {
    last: Option<u64>,
    heading: f32,
    integral: f32,
    filtered: f32,
    slope: f32,
    trim: f32,
    output: [f32; 2],
}

fn wrap(deg: f32) -> f32 {
    if deg > 180.0 { deg - 360.0 } else if deg < -180.0 { deg + 360.0 } else { deg }
}

impl Steering {
    // Process fresh MPU samples once, independently of I2C frame timing.
    fn update(&mut self, (us,yaw,rate): (u64,f32,f32), turn: f32, base: f32) {
        let Some(last) = self.last.replace(us) else {
            self.heading = yaw;
            self.filtered = rate;
            return;
        };
        if us <= last { return; }
        let dt = ((us-last) as f32 * 0.000001).clamp(0.005,0.100);
        let alpha = dt / (0.045 + dt);
        let old = self.filtered;
        self.filtered += alpha * (rate - old);
        self.slope += alpha * ((self.filtered-old)/dt - self.slope);
        let (error, derivative, (kp,ki,kd)) = if turn == 0.0 {
            (wrap(self.heading-yaw), -self.filtered, HEADING)
        } else {
            // Initial calibration: 40..60% maps to 45..105 degrees/s.
            let target = turn * (45.0 + 3.0*(base-40.0));
            (target-self.filtered, -self.slope, RATE)
        };
        let pd = kp*error + kd*derivative;
        let candidate = (self.integral + ki*error*dt).clamp(-3.0,3.0);
        if (pd+candidate).abs() < TRIM || error*self.integral < 0.0 {
            self.integral = candidate;
        }
        self.trim = (pd + self.integral).clamp(-TRIM,TRIM);
    }

    /// Input is a validated equal-magnitude pair. None means IMU deliberately off.
    pub fn step(&mut self, pair: (i8,i8), sample: Option<(u64,f32,f32)>, max: u8) -> (i8,i8) {
        let base = pair.0.unsigned_abs() as f32;
        let turn = if pair.0 == pair.1 { 0.0 } else { pair.0.signum() as f32 };
        if let Some(data) = sample { self.update(data,turn,base); }
        else { self.trim = 0.0; }
        let floor = base.min(40.0);
        let mut result = [0i8;2];
        for (i,cmd) in [pair.0,pair.1].into_iter().enumerate() {
            let sign = cmd.signum() as f32;
            let correction = if i==0 { self.trim } else { -self.trim };
            let target = (base + sign*correction).clamp(floor, max as f32);
            let prev = self.output[i];
            self.output[i] = if prev==0.0 { floor } else {
                prev + (target-prev).clamp(-RAMP_PER_FRAME,RAMP_PER_FRAME)
            };
            result[i] = cmd.signum() * (self.output[i]+0.5) as i8;
        }
        (result[0],result[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ramp_and_wrap() {
        let mut s=Steering::default();
        assert_eq!(s.step((50,50),None,60),(40,40));
        assert_eq!(s.step((50,50),None,60),(42,42));
        assert_eq!(wrap(179.0 - -179.0),-2.0);
        assert_eq!(wrap(-179.0 - 179.0),2.0);
    }
    #[test]
    fn drift_correction_and_turn_braking() {
        for direction in [1i8,-1] {
            let mut s=Steering::default();
            let mut t=Steering::default();
            for i in 0..20 {
                let now=i*20000u64;
                let d=direction*50;
                let (l,r)=s.step((d,d),Some((now,if i==0 {0.0} else {6.0},0.0)),60);
                let (a,b)=t.step((d,-d),Some((now,0.0,160.0*direction as f32)),60);
                if i==19 {
                    assert!(l<r);
                    assert!(a.abs()<50 && a.abs()>=40 && a == -b);
                }
            }
        }
    }
}
