//! Dedicated I2C1 controller. Only the Uno owns the wheel outputs.
use crate::{
    actuators::control,
    config::{
        actuators as cfg,
        hardware::{MotorScl, MotorSda},
    },
};
use dcleaning::{actuator_fsm::State, domain::steering::MAX_STEER_DUTY};
use embassy_time::{with_timeout, Duration, Instant, Timer};
use esp_hal::{
    i2c::master::{BusTimeout, Config, I2c},
    peripherals::I2C1,
    time::Rate,
};

fn crc(bytes: &[u8]) -> u8 {
    let mut value = 0u8;
    for byte in bytes {
        value ^= *byte;
        for _ in 0..8 {
            value = if value & 128 != 0 {
                (value << 1) ^ 7
            } else {
                value << 1
            };
        }
    }
    value
}

/// Require a confirmed STOP at boot. Any link failure revokes the shared lease
/// and only STOP frames are sent until RECOVERY_REPLIES good echoes in a row.
/// A revoked lease is never resumed. Fault cannot count as confirmed idle.
#[embassy_executor::task]
pub async fn run(port: I2C1<'static>, sda: MotorSda, scl: MotorScl) {
    let config = Config::default()
        .with_frequency(Rate::from_hz(cfg::MOTOR_BUS_HZ))
        .with_timeout(BusTimeout::BusCycles(100));
    let Ok(driver) = I2c::new(port, config) else {
        control::status(true, State::Fault);
        esp_println::println!("Motor I2C1 initialization failed");
        return;
    };
    let mut bus = driver.with_sda(sda).with_scl(scl).into_async();
    let mut steering = dcleaning::domain::steering::Steering::default();
    let mut seq = 0u8;
    let mut ready = false;
    let mut faulted = false;
    let mut good = 0u8;
    loop {
        let mut frame = [0xD3, seq, 0, 0, 0, 0];
        if ready {
            if let Some(l) = control::current() {
                let now = Instant::now().as_millis();
                let ttl = l
                    .expires
                    .as_millis()
                    .saturating_sub(now + cfg::LINK_TIMEOUT_MS + 1)
                    .min(cfg::REMOTE_LEASE_MS);
                if ttl > 0 && (l.left != 0 || l.right != 0) {
                    // Manual and cleaning drives hold heading or turn rate from the IMU.
                    let output = if l.manual_drive || l.navigation {
                        use crate::config::{drive, navigation as nav, sensors};
                        let sample = crate::sensors::steering_sample();
                        if sensors::imu() && sample.is_none() {
                            control::stop();
                            None
                        } else {
                            let logical =
                                (l.left * nav::LEFT_POLARITY, l.right * nav::RIGHT_POLARITY);
                            let (left, right) = steering.step(
                                logical,
                                sample,
                                if l.navigation {
                                    MAX_STEER_DUTY
                                } else {
                                    drive::MAX_DUTY
                                },
                            );
                            frame[0] = 0xD4;
                            Some((left * nav::LEFT_POLARITY, right * nav::RIGHT_POLARITY))
                        }
                    } else {
                        Some((l.left, l.right))
                    };
                    if let Some((left, right)) = output {
                        frame[2] = left as u8;
                        frame[3] = right as u8;
                        frame[4] = ttl as u8;
                        control::status(true, State::Active);
                    }
                }
            }
        }
        if frame[0] != 0xD4 {
            steering = Default::default();
        }
        frame[5] = crc(&frame[..5]);
        let sonar = crate::config::sensors::sonar();
        let mut reply = [0u8; 10];
        let length = if sonar { 10 } else { 6 };
        let result = with_timeout(
            Duration::from_millis(cfg::LINK_TRANSFER_TIMEOUT_MS),
            bus.write_read_async(cfg::UNO_ADDRESS, &frame, &mut reply[..length]),
        )
        .await;
        let failed = !matches!(result, Ok(Ok(())))
            || reply[..6] != frame
            || (sonar && crc(&reply[..9]) != reply[9]);
        if failed {
            // Report only the first failure so a dead link does not flood serial.
            if !faulted {
                match result {
                    Err(_) => esp_println::println!("Motor link fault: transfer timed out"),
                    Ok(Err(error)) => esp_println::println!("Motor link fault: I2C {:?}", error),
                    Ok(Ok(())) => esp_println::println!(
                        "Motor link fault: bad reply, sent {:02x?} got {:02x?}",
                        frame,
                        &reply[..length]
                    ),
                }
            }
            faulted = true;
            good = 0;
            ready = false; // only zero frames from here on
            control::status(true, State::Fault); // also revokes the lease
            seq = seq.wrapping_add(1);
            Timer::after_millis(cfg::RECOVERY_DELAY_MS).await;
            continue;
        }
        if sonar {
            let mm = u16::from_le_bytes([reply[6], reply[7]]);
            crate::sensors::sonar_sample(if reply[8] <= 150 { mm } else { 0 });
        }
        if faulted {
            good += 1;
            if good >= cfg::RECOVERY_REPLIES {
                faulted = false;
                esp_println::println!("Motor link recovered");
            }
        }
        if !faulted {
            if frame[4] == 0 {
                control::status(true, State::Idle);
            }
            ready = true;
        }
        seq = seq.wrapping_add(1);
        Timer::after_millis(cfg::POLL_MS).await;
    }
}
