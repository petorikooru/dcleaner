//! Sensor tasks and timestamped latest-value interfaces.
mod bus;
mod distance;
mod imu;
mod barometer;
mod battery;

use core::cell::RefCell;
use serde::Serialize;
use embassy_executor::Spawner;
use embassy_sync::blocking_mutex::{raw::CriticalSectionRawMutex, Mutex};
use embassy_time::{Duration, Instant};
use esp_hal::{i2c::master::{BusTimeout, Config, I2c}, peripherals::{ADC1, I2C0}, time::Rate};
use static_cell::StaticCell;
use crate::config::sensors as cfg;
use dcleaning::sensor_math::ImuSample;

static BUS: StaticCell<bus::Bus> = StaticCell::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State { Initializing, Sampling, Recovering }

/// A latest value with its monotonic sample time; failed or stale samples
/// must not be mistaken for valid measurements.
struct Latest<T: Copy>(Mutex<CriticalSectionRawMutex, RefCell<Option<(Instant, Option<T>, bool)>>>);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SensorHealth { Waiting, Healthy, Fault }
impl<T: Copy> Latest<T> {
    const fn new() -> Self { Self(Mutex::new(RefCell::new(None))) }
    fn set(&self, value: Option<T>) {
        self.0.lock(|cell| *cell.borrow_mut() = Some((Instant::now(), value, value.is_some())));
    }
    /// An invalid range may be a normal no-target measurement, not a bus fault.
    fn publish_range(&self, value: Option<T>) {
        self.0.lock(|cell| *cell.borrow_mut() = Some((Instant::now(), value, true)));
    }
    fn health(&self, max_age_ms: u64) -> SensorHealth {
        self.0.lock(|cell| match *cell.borrow() {
            None => SensorHealth::Waiting,
            Some((at, _, true)) if Instant::now().duration_since(at) <= Duration::from_millis(max_age_ms) =>
                SensorHealth::Healthy,
            Some(_) => SensorHealth::Fault,
        })
    }
    /// Diagnostics observe metadata only; sensor tasks retain peripheral ownership.
    fn diagnostic(&self, max_age_ms: u64) -> SampleStatus {
        self.0.lock(|cell| match *cell.borrow() {
            None => SampleStatus { state: "WAITING", age_ms: None },
            Some((at, value, valid)) => {
                let age_ms = Instant::now().duration_since(at).as_millis();
                let state = if age_ms > max_age_ms {
                    "STALE"
                } else if !valid {
                    "FAULT"
                } else if value.is_none() {
                    "NO_READING"
                } else {
                    "OK"
                };
                SampleStatus { state, age_ms: Some(age_ms) }
            }
        })
    }
    fn get(&self, max_age_ms: u64) -> Option<T> {
        self.0.lock(|cell| cell.borrow().as_ref().and_then(|(at, value, _)| {
            if Instant::now().duration_since(*at) <= Duration::from_millis(max_age_ms) { *value } else { None }
        }))
    }
}

static DISTANCE: Latest<u32> = Latest::new();
static IMU: Latest<(ImuSample, Option<f32>)> = Latest::new();
static BAROMETER: Latest<(f32, f32)> = Latest::new();
static BATTERY: Latest<f32> = Latest::new();

/// Sensor faults and missing/stale data are observable without reading peripherals.
pub fn health() -> SensorHealth {
    let states = [
        DISTANCE.health(u64::from(cfg::DISTANCE_PERIOD_MS) * 3),
        IMU.health(cfg::IMU_PERIOD_MS * 5),
        BAROMETER.health(cfg::BAROMETER_PERIOD_MS * 3),
        BATTERY.health(cfg::BATTERY_PERIOD_MS * 3),
    ];
    if states.contains(&SensorHealth::Fault) { SensorHealth::Fault }
    else if states.iter().all(|state| *state == SensorHealth::Healthy) { SensorHealth::Healthy }
    else { SensorHealth::Waiting }
}

#[derive(Serialize)]
pub struct Snapshot {
    pub distance_mm: Option<u32>,
    pub accel_mps2: Option<[f32;3]>,
    pub gyro_dps: Option<[f32;3]>,
    pub yaw_deg: Option<f32>,
    pub temperature_c: Option<f32>,
    pub pressure_hpa: Option<f32>,
    pub battery_v: Option<f32>,
}

pub fn snapshot() -> Snapshot {
    let imu = IMU.get(cfg::IMU_PERIOD_MS * 5);
    let baro = BAROMETER.get(cfg::BAROMETER_PERIOD_MS * 3);
    Snapshot {
        distance_mm: DISTANCE.get(u64::from(cfg::DISTANCE_PERIOD_MS) * 3),
        accel_mps2: imu.map(|(m,_)| m.accel_mps2),
        gyro_dps: imu.map(|(m,_)| m.gyro_dps),
        yaw_deg: imu.and_then(|(_,yaw)| yaw),
        temperature_c: baro.map(|(temp,_)| temp),
        pressure_hpa: baro.map(|(_,pressure)| pressure),
        battery_v: BATTERY.get(cfg::BATTERY_PERIOD_MS * 3),
    }
}

pub fn spawn(spawner: Spawner, i2c: I2C0<'static>, sda: crate::config::hardware::SdaPin,
    scl: crate::config::hardware::SclPin, adc: ADC1<'static>, pin: crate::config::hardware::BatteryPin) {
    match I2c::new(i2c, Config::default().with_frequency(Rate::from_hz(cfg::I2C_HZ))
        .with_timeout(BusTimeout::BusCycles(cfg::I2C_STRETCH_CYCLES))) {
        Ok(driver) => {
            let shared = BUS.init(bus::Bus::new(driver.with_sda(sda).with_scl(scl).into_async()));
            let device = bus::Device(shared);
            if let Err(e) = spawner.spawn(distance::run(device)) {
                esp_println::println!("VL53L1X spawn: {:?}", e);
            }
            if let Err(e) = spawner.spawn(imu::run(device)) {
                esp_println::println!("MPU6050 spawn: {:?}", e);
            }
            if let Err(e) = spawner.spawn(barometer::run(device)) {
                esp_println::println!("BMP280 spawn: {:?}", e);
            }
        }
        Err(e) => esp_println::println!("Sensor bus init: {:?}", e),
    }
    if let Err(e) = spawner.spawn(battery::run(adc, pin)) {
        esp_println::println!("Battery spawn: {:?}", e);
    }
}

/// Individual sensor status and monotonic age of the last publication.
#[derive(Serialize)]
pub struct SampleStatus {
    pub state: &'static str,
    pub age_ms: Option<u64>,
}

#[derive(Serialize)]
pub struct Diagnostics {
    pub distance: SampleStatus,
    pub imu: SampleStatus,
    pub barometer: SampleStatus,
    pub battery: SampleStatus,
    pub readings: Snapshot,
}

pub fn diagnostics() -> Diagnostics {
    Diagnostics {
        distance: DISTANCE.diagnostic(u64::from(cfg::DISTANCE_PERIOD_MS) * 3),
        imu: IMU.diagnostic(cfg::IMU_PERIOD_MS * 5),
        barometer: BAROMETER.diagnostic(cfg::BAROMETER_PERIOD_MS * 3),
        battery: BATTERY.diagnostic(cfg::BATTERY_PERIOD_MS * 3),
        readings: snapshot(),
    }
}
