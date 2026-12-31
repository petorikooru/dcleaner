//! MPU6050 accelerometer/gyro. Relative yaw is gyro-Z integration in the
//! robot's level frame, not absolute heading.
use super::{bus::Device, fail, scan_bus, Sensor, State, IMU};
use crate::config::sensors as cfg;
use dcleaning::sensor_math::{imu_from_registers, integrate_yaw, stationary, ImuSample};
use embassy_time::{Instant, Timer};
use embedded_hal_async::i2c::I2c;

#[derive(Debug)]
enum Error {
    Bus,
    Identity,
    Moving,
}

/// WHO_AM_I values accepted at register 0x75: MPU6050 (0x68), MPU6500 (0x70),
/// MPU9250 (0x71) and clones (0x38, 0x34, 0x3A). All share the register map
/// and the ±250 dps / ±2 g scaling used here.
const WHO_AM_I_OK: [u8; 6] = [0x68, 0x70, 0x71, 0x38, 0x34, 0x3A];

async fn initialize(bus: &mut Device) -> Result<u8, Error> {
    use core::fmt::Write;
    let mut id = [0];
    let mut seen = heapless::String::<80>::new();
    for addr in cfg::MPU6050_ADDRESSES {
        let probe = bus.write_read(addr, &[0x75], &mut id).await;
        match probe {
            Ok(()) if !WHO_AM_I_OK.contains(&id[0]) => {
                let _ = write!(seen, "{:#04x}:WHO_AM_I={:#04x} ", addr, id[0]);
            }
            Err(_) => {
                let _ = write!(seen, "{:#04x}:no ack ", addr);
            }
            Ok(()) => {}
        }
        if probe.is_ok() && WHO_AM_I_OK.contains(&id[0]) {
            bus.write(addr, &[0x6b, 0x80])
                .await
                .map_err(|_| Error::Bus)?;
            Timer::after_millis(100).await;
            bus.write(addr, &[0x6b, 0x01])
                .await
                .map_err(|_| Error::Bus)?;
            // DLPF 3, 50 Hz sample rate, ±250 dps, ±2g.
            bus.write(addr, &[0x19, 19, 3, 0, 0])
                .await
                .map_err(|_| Error::Bus)?;
            Timer::after_millis(100).await;
            return Ok(addr);
        }
    }
    fail(Sensor::Imu, format_args!("not found: {}", seen.trim_end()));
    Err(Error::Identity)
}

async fn read(bus: &mut Device, addr: u8) -> Result<ImuSample, Error> {
    let mut bytes = [0; 14];
    bus.write_read(addr, &[0x3b], &mut bytes)
        .await
        .map_err(|_| Error::Bus)?;
    Ok(imu_from_registers(bytes))
}

async fn calibrate(bus: &mut Device, addr: u8) -> Result<[f32; 3], Error> {
    let mut sum = [0.0; 3];
    if cfg::IMU_CAL_SAMPLES == 0 {
        return Err(Error::Moving);
    }
    for _ in 0..cfg::IMU_CAL_SAMPLES {
        let sample = read(bus, addr).await?;
        if !stationary(&sample) {
            let (a, g) = (sample.accel_mps2, sample.gyro_dps);
            fail(
                Sensor::Imu,
                format_args!(
                    "calibration: not still/level a={:.1},{:.1},{:.1} g={:.1},{:.1},{:.1}",
                    a[0], a[1], a[2], g[0], g[1], g[2]
                ),
            );
            return Err(Error::Moving);
        }
        for (value, rate) in sum.iter_mut().zip(sample.gyro_dps) {
            *value += rate;
        }
        Timer::after_millis(cfg::IMU_PERIOD_MS).await;
    }
    Ok(sum.map(|v| v / cfg::IMU_CAL_SAMPLES as f32))
}

#[embassy_executor::task]
pub async fn run(mut bus: Device) {
    if cfg::IMU_PERIOD_MS < 20 || cfg::IMU_PERIOD_MS > 1000 || cfg::IMU_CAL_SAMPLES == 0 {
        fail(Sensor::Imu, format_args!("invalid sampling configuration"));
        return;
    }
    let mut state = State::Initializing;
    let mut failures = 0u32;
    let mut addr = 0;
    let mut bias = [0.0; 3];
    let mut yaw = 0.0;
    let mut previous = Instant::now();
    loop {
        state = match state {
            State::Initializing => {
                let result = async {
                    let address = initialize(&mut bus).await?;
                    let offsets = calibrate(&mut bus, address).await?;
                    Ok::<_, Error>((address, offsets))
                }
                .await;
                match result {
                    Ok((address, offsets)) => {
                        addr = address;
                        bias = offsets;
                        previous = Instant::now();
                        // Heading is relative: a fresh calibration starts a new zero.
                        yaw = 0.0;
                        esp_println::println!("MPU6050 calibrated at {:#x}", addr);
                        State::Sampling
                    }
                    Err(error) => {
                        IMU.set(None);
                        if matches!(error, Error::Bus) {
                            fail(Sensor::Imu, format_args!("init: I2C bus error"));
                        }
                        // Bus scan on the first failure, then every 10th retry.
                        if failures % 10 == 0 {
                            scan_bus(&mut bus).await;
                        }
                        failures = failures.saturating_add(1);
                        State::Recovering
                    }
                }
            }
            State::Sampling => {
                Timer::after_millis(cfg::IMU_PERIOD_MS).await;
                match read(&mut bus, addr).await {
                    Ok(mut sample) => {
                        let now = Instant::now();
                        let dt = now.duration_since(previous);
                        previous = now;
                        for (rate, offset) in sample.gyro_dps.iter_mut().zip(bias) {
                            *rate -= offset;
                        }
                        let max_gap_us = cfg::IMU_PERIOD_MS * 5 * 1_000;
                        match integrate_yaw(yaw, sample.gyro_dps[2], dt.as_micros(), max_gap_us) {
                            Some(next) => {
                                yaw = next;
                                IMU.set(Some((sample, Some(yaw))));
                                State::Sampling
                            }
                            // Motion during the gap is unknown, so re-zero.
                            None => {
                                IMU.set(None);
                                fail(
                                    Sensor::Imu,
                                    format_args!("sample gap {} ms: recalibrating", dt.as_millis()),
                                );
                                State::Initializing
                            }
                        }
                    }
                    Err(error) => {
                        IMU.set(None);
                        fail(Sensor::Imu, format_args!("read: {:?}", error));
                        State::Recovering
                    }
                }
            }
            State::Recovering => {
                Timer::after_millis(cfg::RETRY_MS).await;
                State::Initializing
            }
        };
    }
}
