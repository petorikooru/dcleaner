//! VL53L1X ULD async distance task. Invalid range status is not a distance.
use super::{bus::Device, fail, Sensor, State, DISTANCE};
use crate::config::sensors as cfg;
use embassy_time::{with_timeout, Delay, Duration, Timer};
use vl53l1x_driver::{InitConfig, IoVoltage, Vl53l1xAsync};

type Driver = Vl53l1xAsync<Device, Delay>;
type Error = vl53l1x_driver::Error<super::bus::BusError>;

async fn initialize(driver: &mut Driver) -> Result<(), Error> {
    driver.wait_for_boot().await?;
    // Select the module's sensor-side I/O voltage. The board-side bus is 3.3 V.
    let voltage = if cfg::VL53L1X_IO_2V8 {
        IoVoltage::V2_8
    } else {
        IoVoltage::V1_8
    };
    driver
        .init_with(InitConfig::new().with_io_voltage(voltage))
        .await?;
    driver
        .set_inter_measurement_ms(cfg::DISTANCE_PERIOD_MS)
        .await?;
    driver.start_ranging().await
}

async fn sample(driver: &mut Driver) -> Result<Option<u32>, Error> {
    loop {
        if driver.is_data_ready().await? {
            break;
        }
        Timer::after_millis(10).await;
    }
    let result = driver.result().await?;
    driver.clear_interrupt().await?;
    Ok(
        (result.status.is_valid() && (40..=4000).contains(&result.distance_mm))
            .then_some(u32::from(result.distance_mm)),
    )
}

#[embassy_executor::task]
pub async fn run(device: Device) {
    if cfg::DISTANCE_PERIOD_MS <= 100 || cfg::DISTANCE_PERIOD_MS > 10_000 {
        fail(Sensor::Distance, format_args!("invalid period"));
        return;
    }
    let mut driver = match Driver::with_address(device, Delay, cfg::VL53L1X_ADDRESS) {
        Ok(driver) => driver,
        Err(_) => {
            fail(Sensor::Distance, format_args!("invalid address"));
            return;
        }
    };
    let mut state = State::Initializing;
    loop {
        state = match state {
            State::Initializing => {
                match with_timeout(Duration::from_secs(3), initialize(&mut driver)).await {
                    Ok(Ok(())) => State::Sampling,
                    Ok(Err(_)) => {
                        DISTANCE.set(None);
                        fail(
                            Sensor::Distance,
                            format_args!("init failed (driver/bus error)"),
                        );
                        State::Recovering
                    }
                    Err(_) => {
                        DISTANCE.set(None);
                        fail(Sensor::Distance, format_args!("init timed out (3 s)"));
                        State::Recovering
                    }
                }
            }
            State::Sampling => {
                match with_timeout(
                    Duration::from_millis(u64::from(cfg::DISTANCE_PERIOD_MS) * 3),
                    sample(&mut driver),
                )
                .await
                {
                    Ok(Ok(value)) => {
                        DISTANCE.publish_range(value);
                        State::Sampling
                    }
                    Ok(Err(_)) => {
                        DISTANCE.set(None);
                        fail(
                            Sensor::Distance,
                            format_args!("read failed (driver/bus error)"),
                        );
                        State::Recovering
                    }
                    Err(_) => {
                        DISTANCE.set(None);
                        fail(Sensor::Distance, format_args!("read timed out"));
                        State::Recovering
                    }
                }
            }
            State::Recovering => {
                let _ = with_timeout(Duration::from_millis(200), driver.stop_ranging()).await;
                Timer::after_millis(cfg::RETRY_MS).await;
                State::Initializing
            }
        };
    }
}
