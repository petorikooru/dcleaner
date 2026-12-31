//! Pure sensor conversions, independently testable on the host.
pub const STANDARD_GRAVITY: f32 = 9.80665;

#[derive(Clone, Copy, Debug)]
pub struct ImuSample {
    pub accel_mps2: [f32; 3],
    pub gyro_dps: [f32; 3],
}

pub fn imu_from_registers(data: [u8; 14]) -> ImuSample {
    let signed = |i: usize| i16::from_be_bytes([data[i], data[i + 1]]) as f32;
    ImuSample {
        accel_mps2: core::array::from_fn(|i| signed(i * 2) * STANDARD_GRAVITY / 16384.0),
        gyro_dps: core::array::from_fn(|i| signed(8 + i * 2) / 131.0),
    }
}

pub fn stationary(sample: &ImuSample) -> bool {
    let a = sample.accel_mps2;
    let norm_sq = a[0] * a[0] + a[1] * a[1] + a[2] * a[2];
    norm_sq >= (0.85 * STANDARD_GRAVITY) * (0.85 * STANDARD_GRAVITY)
        && norm_sq <= (1.15 * STANDARD_GRAVITY) * (1.15 * STANDARD_GRAVITY)
        && sample.gyro_dps.iter().all(|v| v.abs() < 5.0)
}

/// Integrate a bias-corrected yaw rate into [-180, 180) degrees. Returns `None`
/// when the sample gap is too long for the heading to be trusted.
pub fn integrate_yaw(yaw_deg: f32, rate_dps: f32, dt_us: u64, max_gap_us: u64) -> Option<f32> {
    if dt_us > max_gap_us {
        return None;
    }
    let mut yaw = (yaw_deg + rate_dps * dt_us as f32 / 1_000_000.0 + 180.0) % 360.0;
    if yaw < 0.0 {
        yaw += 360.0;
    }
    Some(yaw - 180.0)
}

pub fn battery_voltage(
    millivolts: f32,
    top: u32,
    bottom: u32,
    gain: f32,
    offset: f32,
) -> Option<f32> {
    if top == 0
        || bottom == 0
        || !gain.is_finite()
        || gain <= 0.0
        || !offset.is_finite()
        || !millivolts.is_finite()
        || millivolts < 0.0
    {
        return None;
    }
    let v = millivolts * (top as f32 + bottom as f32) / bottom as f32 / 1000.0 * gain + offset;
    (v.is_finite() && (0.0..=20.0).contains(&v)).then_some(v)
}

/// BMP280 factory coefficients, little endian as specified by Bosch.
#[derive(Clone, Copy)]
pub struct BmpCalibration {
    t1: u16,
    t2: i16,
    t3: i16,
    p1: u16,
    p2: i16,
    p3: i16,
    p4: i16,
    p5: i16,
    p6: i16,
    p7: i16,
    p8: i16,
    p9: i16,
}

impl BmpCalibration {
    pub fn from_bytes(b: [u8; 24]) -> Option<Self> {
        let u = |i| u16::from_le_bytes([b[i], b[i + 1]]);
        let s = |i| i16::from_le_bytes([b[i], b[i + 1]]);
        let c = Self {
            t1: u(0),
            t2: s(2),
            t3: s(4),
            p1: u(6),
            p2: s(8),
            p3: s(10),
            p4: s(12),
            p5: s(14),
            p6: s(16),
            p7: s(18),
            p8: s(20),
            p9: s(22),
        };
        (c.t1 != 0 && c.t1 != u16::MAX && c.p1 != 0 && c.p1 != u16::MAX).then_some(c)
    }

    /// Bosch floating-point compensation equations. Returns °C and hPa.
    pub fn compensate(&self, adc_t: u32, adc_p: u32) -> Option<(f32, f32)> {
        if adc_t > 0xfffff || adc_p > 0xfffff || adc_t == 0x80000 || adc_p == 0x80000 {
            return None;
        }
        let t = adc_t as f64;
        let x = (t / 16384.0 - self.t1 as f64 / 1024.0) * self.t2 as f64;
        let d = t / 131072.0 - self.t1 as f64 / 8192.0;
        let fine = x + d * d * self.t3 as f64;
        let temp = fine / 5120.0;
        let mut v1 = fine / 2.0 - 64000.0;
        let mut v2 = v1 * v1 * self.p6 as f64 / 32768.0;
        v2 += v1 * self.p5 as f64 * 2.0;
        v2 = v2 / 4.0 + self.p4 as f64 * 65536.0;
        v1 = (self.p3 as f64 * v1 * v1 / 524288.0 + self.p2 as f64 * v1) / 524288.0;
        v1 = (1.0 + v1 / 32768.0) * self.p1 as f64;
        if v1 == 0.0 {
            return None;
        }
        let mut p = (1048576.0 - adc_p as f64 - v2 / 4096.0) * 6250.0 / v1;
        p +=
            (self.p9 as f64 * p * p / 2147483648.0 + p * self.p8 as f64 / 32768.0 + self.p7 as f64)
                / 16.0;
        let hpa = p / 100.0;
        if !(-40.0..=85.0).contains(&temp) || !(300.0..=1100.0).contains(&hpa) {
            return None;
        }
        Some((temp as f32, hpa as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn divider() {
        let adc = 16800.0 * 3900.0 / 50900.0;
        assert!((battery_voltage(adc, 47000, 3900, 1.0, 0.0).unwrap() - 16.8).abs() < 0.001);
        assert!(battery_voltage(1000.0, 47000, 0, 1.0, 0.0).is_none());
    }
    #[test]
    fn imu_scale() {
        let mut b = [0; 14];
        b[4..6].copy_from_slice(&16384i16.to_be_bytes());
        b[12..14].copy_from_slice(&131i16.to_be_bytes());
        let m = imu_from_registers(b);
        assert!((m.accel_mps2[2] - STANDARD_GRAVITY).abs() < 0.001);
        assert_eq!(m.gyro_dps[2], 1.0);
        assert!(stationary(&m));
    }
    #[test]
    fn bosch_reference() {
        let words = [
            27504i16,
            26435,
            -1000,
            36477u16 as i16,
            -10685,
            3024,
            2855,
            140,
            -7,
            15500,
            -14600,
            6000,
        ];
        let mut b = [0; 24];
        for (i, w) in words.iter().enumerate() {
            b[2 * i..2 * i + 2].copy_from_slice(&w.to_le_bytes());
        }
        let (t, p) = BmpCalibration::from_bytes(b)
            .unwrap()
            .compensate(519888, 415148)
            .unwrap();
        assert!((t - 25.08).abs() < 0.01);
        assert!((p - 1006.53).abs() < 0.1);
    }
}

#[cfg(test)]
mod yaw_tests {
    use super::integrate_yaw;

    fn close(value: Option<f32>, expected: f32) -> bool {
        value.is_some_and(|v| (v - expected).abs() < 0.001)
    }

    #[test]
    fn integrates_and_wraps() {
        assert!(close(integrate_yaw(0.0, 90.0, 20_000, 100_000), 1.8));
        assert!(close(integrate_yaw(179.0, 100.0, 20_000, 100_000), -179.0));
        assert!(close(integrate_yaw(-179.0, -100.0, 20_000, 100_000), 179.0));
    }

    #[test]
    fn long_gap_is_rejected_and_next_sample_integrates() {
        assert!(close(integrate_yaw(10.0, 0.0, 100_000, 100_000), 10.0));
        assert_eq!(integrate_yaw(10.0, 0.0, 100_001, 100_000), None);
        assert!(close(integrate_yaw(0.0, 50.0, 20_000, 100_000), 1.0));
    }
}
