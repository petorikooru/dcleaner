//! Dedicated I2C1 controller. Only the Uno owns the wheel outputs.
use crate::{actuators::control, config::{actuators as cfg, hardware::{MotorSda, MotorScl}}};
use dcleaning::actuator_fsm::State;
use embassy_time::{with_timeout, Duration, Instant, Timer};
use esp_hal::{i2c::master::{BusTimeout, Config, I2c}, peripherals::I2C1, time::Rate};

fn crc(bytes: &[u8]) -> u8 {
    let mut value = 0u8;
    for byte in bytes {
        value ^= *byte;
        for _ in 0..8 {
            value = if value & 128 != 0 { (value << 1) ^ 7 } else { value << 1 };
        }
    }
    value
}

/// Require a confirmed STOP at boot. Any later link failure revokes the
/// shared lease and requires a reset. Fault cannot count as confirmed idle.
#[embassy_executor::task]
pub async fn run(port: I2C1<'static>, sda: MotorSda, scl: MotorScl) {
    let config = Config::default().with_frequency(Rate::from_hz(cfg::MOTOR_BUS_HZ))
        .with_timeout(BusTimeout::BusCycles(100));
    let Ok(driver) = I2c::new(port, config) else {
        control::status(true, State::Fault);
        esp_println::println!("Motor I2C1 initialization failed");
        return;
    };
    let mut bus = driver.with_sda(sda).with_scl(scl).into_async();
    let mut seq = 0u8;
    let mut ready = false;
    loop {
        let mut frame = [0xD3, seq, 0, 0, 0, 0];
        if ready {
            if let Some(l) = control::current() {
                let now = Instant::now().as_millis();
                let ttl = l.expires.as_millis().saturating_sub(now + cfg::LINK_TIMEOUT_MS + 1)
                    .min(cfg::REMOTE_LEASE_MS);
                if ttl > 0 && (l.left != 0 || l.right != 0) {
                    frame[2] = l.left as u8;
                    frame[3] = l.right as u8;
                    frame[4] = ttl as u8;
                    control::status(true, State::Active);
                }
            }
        }
        frame[5] = crc(&frame[..5]);
        let sonar = crate::config::sensors::sonar();
        let mut reply = [0u8; 10];
        let length = if sonar { 10 } else { 6 };
        let result = with_timeout(Duration::from_millis(cfg::LINK_TIMEOUT_MS),
            bus.write_read_async(cfg::UNO_ADDRESS, &frame, &mut reply[..length])).await;
        if !matches!(result, Ok(Ok(()))) || reply[..6] != frame || (sonar && crc(&reply[..9]) != reply[9]) {
            control::status(true, State::Fault);
            esp_println::println!("Motor link fault: check Uno and reset ESP");
            // No further motion refreshes. Try an immediate STOP too.
            let mut stop = [0xD3, seq.wrapping_add(1), 0, 0, 0, 0];
            stop[5] = crc(&stop[..5]);
            if !matches!(with_timeout(Duration::from_millis(cfg::LINK_TIMEOUT_MS),
                bus.write_async(cfg::UNO_ADDRESS, &stop)).await, Ok(Ok(()))) {
                esp_println::println!("STOP delivery failed; relying on Uno timeout");
            }
            return;
        }
        if sonar {
            let mm = u16::from_le_bytes([reply[6], reply[7]]);
            crate::sensors::sonar_sample(if reply[8] <= 150 { mm } else { 0 });
        }
        if frame[4] == 0 {
            control::status(true, State::Idle);
        }
        ready = true;
        seq = seq.wrapping_add(1);
        Timer::after_millis(cfg::POLL_MS).await;
    }
}
