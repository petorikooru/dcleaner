//! BMP280 barometer. BMP180/BME280/unknown chip IDs are rejected.
use super::{bus::Device, fail, Sensor, State, BAROMETER};
use crate::config::sensors as cfg;
use dcleaning::sensor_math::BmpCalibration;
use embassy_time::Timer;
use embedded_hal_async::i2c::I2c;

#[derive(Debug)]
enum Error {
    Bus,
    Identity,
    Calibration,
    Conversion,
}

async fn initialize(bus: &mut Device) -> Result<(u8, BmpCalibration), Error> {
    let mut id = [0];
    for address in cfg::BMP280_ADDRESSES {
        if bus.write_read(address, &[0xd0], &mut id).await.is_ok() && id[0] == 0x58 {
            bus.write(address, &[0xe0, 0xb6])
                .await
                .map_err(|_| Error::Bus)?;
            Timer::after_millis(10).await;
            let mut status = [0];
            bus.write_read(address, &[0xf3], &mut status)
                .await
                .map_err(|_| Error::Bus)?;
            if status[0] & 1 != 0 {
                return Err(Error::Calibration);
            }
            let mut coefficients = [0; 24];
            bus.write_read(address, &[0x88], &mut coefficients)
                .await
                .map_err(|_| Error::Bus)?;
            return Ok((
                address,
                BmpCalibration::from_bytes(coefficients).ok_or(Error::Calibration)?,
            ));
        }
    }
    Err(Error::Identity)
}

async fn sample(
    bus: &mut Device,
    addr: u8,
    calibration: &BmpCalibration,
) -> Result<(f32, f32), Error> {
    // Forced measurement, temperature x2, pressure x4. No continuous polling.
    bus.write(addr, &[0xf4, 0x4d])
        .await
        .map_err(|_| Error::Bus)?;
    Timer::after_millis(25).await;
    let mut status = [0];
    bus.write_read(addr, &[0xf3], &mut status)
        .await
        .map_err(|_| Error::Bus)?;
    if status[0] & 0x09 != 0 {
        return Err(Error::Conversion);
    }
    let mut raw = [0; 6];
    bus.write_read(addr, &[0xf7], &mut raw)
        .await
        .map_err(|_| Error::Bus)?;
    let value =
        |i| (u32::from(raw[i]) << 12) | (u32::from(raw[i + 1]) << 4) | (u32::from(raw[i + 2]) >> 4);
    calibration
        .compensate(value(3), value(0))
        .ok_or(Error::Conversion)
}

#[embassy_executor::task]
pub async fn run(mut bus: Device) {
    let mut state = State::Initializing;
    let mut sensor = None;
    loop {
        state = match state {
            State::Initializing => match initialize(&mut bus).await {
                Ok(value) => {
                    sensor = Some(value);
                    State::Sampling
                }
                Err(error) => {
                    BAROMETER.set(None);
                    fail(Sensor::Barometer, format_args!("init: {:?}", error));
                    State::Recovering
                }
            },
            State::Sampling => {
                let result = match &sensor {
                    Some((addr, cal)) => sample(&mut bus, *addr, cal).await,
                    None => Err(Error::Calibration),
                };
                match result {
                    Ok(value) => {
                        BAROMETER.set(Some(value));
                        Timer::after_millis(cfg::BAROMETER_PERIOD_MS).await;
                        State::Sampling
                    }
                    Err(error) => {
                        BAROMETER.set(None);
                        fail(Sensor::Barometer, format_args!("read: {:?}", error));
                        State::Recovering
                    }
                }
            }
            State::Recovering => {
                sensor = None;
                Timer::after_millis(cfg::RETRY_MS).await;
                State::Initializing
            }
        };
    }
}
