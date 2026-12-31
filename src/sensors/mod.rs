//! Sensor tasks and timestamped latest-value interfaces.
mod barometer;
mod battery;
mod bus;
mod distance;
mod imu;

use crate::config::sensors as cfg;
use core::cell::RefCell;
use dcleaning::sensor_math::ImuSample;
use embassy_executor::Spawner;
use embassy_sync::blocking_mutex::{raw::CriticalSectionRawMutex, Mutex};
use embassy_time::{Duration, Instant};
use esp_hal::{
    i2c::master::{BusTimeout, Config, I2c},
    peripherals::{ADC1, I2C0},
    time::Rate,
};
use serde::Serialize;
use static_cell::StaticCell;

static BUS: StaticCell<bus::Bus> = StaticCell::new();

/// Sensors that can report a last failure reason.
#[derive(Clone, Copy)]
pub(crate) enum Sensor {
    Distance = 0,
    Imu = 1,
    Barometer = 2,
    Battery = 3,
}
impl Sensor {
    fn name(self) -> &'static str {
        match self {
            Self::Distance => {
                if cfg::sonar() {
                    "HC-SR04"
                } else {
                    "VL53L1X"
                }
            }
            Self::Imu => "MPU6050",
            Self::Barometer => "BMP280",
            Self::Battery => "Battery",
        }
    }
}

type Reason = heapless::String<96>;
static ERRORS: Mutex<CriticalSectionRawMutex, RefCell<[Reason; 4]>> = Mutex::new(RefCell::new([
    Reason::new(),
    Reason::new(),
    Reason::new(),
    Reason::new(),
]));
static I2C_FOUND: Mutex<CriticalSectionRawMutex, RefCell<heapless::Vec<u8, 16>>> =
    Mutex::new(RefCell::new(heapless::Vec::new()));

/// Record the last failure reason (shown on /diagnostics) and log it to the
/// serial console. Identical consecutive reasons are logged once.
pub(crate) fn fail(sensor: Sensor, args: core::fmt::Arguments<'_>) {
    use core::fmt::Write;
    let mut msg = Reason::new();
    let _ = msg.write_fmt(args);
    let changed = ERRORS.lock(|cell| {
        let mut errors = cell.borrow_mut();
        let slot = &mut errors[sensor as usize];
        if *slot == msg {
            false
        } else {
            *slot = msg.clone();
            true
        }
    });
    if changed {
        esp_println::println!("{}: {}", sensor.name(), msg);
    }
}

fn last_error(sensor: Sensor) -> Option<Reason> {
    ERRORS.lock(|cell| {
        let slot = cell.borrow()[sensor as usize].clone();
        (!slot.is_empty()).then_some(slot)
    })
}

/// Probe every 7-bit address once and remember which ones ACK.
pub(crate) async fn scan_bus(device: &mut bus::Device) {
    let found = bus::scan(device).await;
    esp_println::println!("I2C scan found: {:02x?}", found.as_slice());
    I2C_FOUND.lock(|cell| *cell.borrow_mut() = found);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Initializing,
    Sampling,
    Recovering,
}

/// A latest value with its monotonic sample time; failed or stale samples
/// must not be mistaken for valid measurements.
struct Latest<T: Copy>(Mutex<CriticalSectionRawMutex, RefCell<Option<(Instant, Option<T>, bool)>>>);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SensorHealth {
    Waiting,
    Healthy,
    Fault,
}
impl<T: Copy> Latest<T> {
    const fn new() -> Self {
        Self(Mutex::new(RefCell::new(None)))
    }
    fn set(&self, value: Option<T>) {
        self.0
            .lock(|cell| *cell.borrow_mut() = Some((Instant::now(), value, value.is_some())));
    }
    /// An invalid range may be a normal no-target measurement, not a bus fault.
    fn publish_range(&self, value: Option<T>) {
        self.0
            .lock(|cell| *cell.borrow_mut() = Some((Instant::now(), value, true)));
    }
    fn health(&self, max_age_ms: u64) -> SensorHealth {
        self.0.lock(|cell| match *cell.borrow() {
            None => SensorHealth::Waiting,
            Some((at, _, true))
                if Instant::now().duration_since(at) <= Duration::from_millis(max_age_ms) =>
            {
                SensorHealth::Healthy
            }
            Some(_) => SensorHealth::Fault,
        })
    }
    /// Diagnostics observe metadata only; sensor tasks retain peripheral ownership.
    fn diagnostic(&self, max_age_ms: u64, sensor: Sensor) -> SampleStatus {
        if matches!(sensor, Sensor::Imu) && !cfg::imu()
            || matches!(sensor, Sensor::Barometer) && !cfg::bmp()
        {
            return SampleStatus {
                state: "DISABLED",
                age_ms: None,
                error: None,
            };
        }
        let status = self.0.lock(|cell| match *cell.borrow() {
            None => SampleStatus {
                state: "WAITING",
                age_ms: None,
                error: None,
            },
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
                SampleStatus {
                    state,
                    age_ms: Some(age_ms),
                    error: None,
                }
            }
        });
        if matches!(status.state, "OK" | "NO_READING") {
            status
        } else {
            SampleStatus {
                error: last_error(sensor),
                ..status
            }
        }
    }
    fn get(&self, max_age_ms: u64) -> Option<T> {
        self.0.lock(|cell| {
            cell.borrow().as_ref().and_then(|(at, value, _)| {
                if Instant::now().duration_since(*at) <= Duration::from_millis(max_age_ms) {
                    *value
                } else {
                    None
                }
            })
        })
    }
}

/// The Uno invalidates missing echoes. Never treat no echo as a clear path.
pub fn sonar_sample(mm: u16) {
    if cfg::sonar() {
        DISTANCE.set((20..=4000).contains(&mm).then_some(u32::from(mm)));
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
        if cfg::imu() {
            IMU.health(cfg::IMU_PERIOD_MS * 5)
        } else {
            SensorHealth::Healthy
        },
        if cfg::bmp() {
            BAROMETER.health(cfg::BAROMETER_PERIOD_MS * 3)
        } else {
            SensorHealth::Healthy
        },
        BATTERY.health(cfg::BATTERY_PERIOD_MS * 3),
    ];
    if states.contains(&SensorHealth::Fault) {
        SensorHealth::Fault
    } else if states.iter().all(|state| *state == SensorHealth::Healthy) {
        SensorHealth::Healthy
    } else {
        SensorHealth::Waiting
    }
}

#[derive(Serialize)]
pub struct Snapshot {
    pub distance_mm: Option<u32>,
    pub accel_mps2: Option<[f32; 3]>,
    pub gyro_dps: Option<[f32; 3]>,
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
        accel_mps2: imu.map(|(m, _)| m.accel_mps2),
        gyro_dps: imu.map(|(m, _)| m.gyro_dps),
        yaw_deg: imu.and_then(|(_, yaw)| yaw),
        temperature_c: baro.map(|(temp, _)| temp),
        pressure_hpa: baro.map(|(_, pressure)| pressure),
        battery_v: BATTERY.get(cfg::BATTERY_PERIOD_MS * 3),
    }
}

pub fn spawn(
    spawner: Spawner,
    i2c: I2C0<'static>,
    sda: crate::config::hardware::SdaPin,
    scl: crate::config::hardware::SclPin,
    adc: ADC1<'static>,
    pin: crate::config::hardware::BatteryPin,
) {
    match I2c::new(
        i2c,
        Config::default()
            .with_frequency(Rate::from_hz(cfg::I2C_HZ))
            .with_timeout(BusTimeout::BusCycles(cfg::I2C_STRETCH_CYCLES)),
    ) {
        Ok(driver) => {
            let shared = BUS.init(bus::Bus::new(
                driver.with_sda(sda).with_scl(scl).into_async(),
            ));
            let device = bus::Device(shared);
            if !cfg::sonar() {
                if let Err(e) = spawner.spawn(distance::run(device)) {
                    fail(Sensor::Distance, format_args!("spawn: {:?}", e));
                }
            }
            if cfg::imu() {
                if let Err(e) = spawner.spawn(imu::run(device)) {
                    fail(Sensor::Imu, format_args!("spawn: {:?}", e));
                }
            }
            if cfg::bmp() {
                if let Err(e) = spawner.spawn(barometer::run(device)) {
                    fail(Sensor::Barometer, format_args!("spawn: {:?}", e));
                }
            }
        }
        Err(e) => esp_println::println!("Sensor bus init: {:?}", e),
    }
    if let Err(e) = spawner.spawn(battery::run(adc, pin)) {
        fail(Sensor::Battery, format_args!("spawn: {:?}", e));
    }
}

/// Individual sensor status and monotonic age of the last publication.
#[derive(Serialize)]
pub struct SampleStatus {
    pub state: &'static str,
    pub age_ms: Option<u64>,
    /// Last failure reason; only present while the sensor is not healthy.
    pub error: Option<Reason>,
}

#[derive(Serialize)]
pub struct Diagnostics {
    pub distance: SampleStatus,
    pub imu: SampleStatus,
    pub barometer: SampleStatus,
    pub battery: SampleStatus,
    pub readings: Snapshot,
    /// 7-bit addresses that ACKed the last bus scan (run after an IMU init failure).
    pub i2c_found: heapless::Vec<u8, 16>,
}

pub fn diagnostics() -> Diagnostics {
    Diagnostics {
        distance: DISTANCE.diagnostic(u64::from(cfg::DISTANCE_PERIOD_MS) * 3, Sensor::Distance),
        imu: IMU.diagnostic(cfg::IMU_PERIOD_MS * 5, Sensor::Imu),
        barometer: BAROMETER.diagnostic(cfg::BAROMETER_PERIOD_MS * 3, Sensor::Barometer),
        battery: BATTERY.diagnostic(cfg::BATTERY_PERIOD_MS * 3, Sensor::Battery),
        readings: snapshot(),
        i2c_found: I2C_FOUND.lock(|cell| cell.borrow().clone()),
    }
}

/// Compact MQTT metadata. Raw error text remains available in setup diagnostics;
/// this bounded index avoids sending arbitrary escaped strings over MQTT.
#[derive(Serialize)]
pub struct RemoteSampleStatus {
    state: &'static str,
    age_ms: Option<u64>,
}
impl From<SampleStatus> for RemoteSampleStatus {
    fn from(v: SampleStatus) -> Self {
        Self {
            state: v.state,
            age_ms: v.age_ms,
        }
    }
}
#[derive(Serialize)]
pub struct RemoteHealth {
    distance: RemoteSampleStatus,
    imu: RemoteSampleStatus,
    barometer: RemoteSampleStatus,
    battery: RemoteSampleStatus,
}
pub fn remote_health() -> RemoteHealth {
    RemoteHealth {
        distance: DISTANCE
            .diagnostic(u64::from(cfg::DISTANCE_PERIOD_MS) * 3, Sensor::Distance)
            .into(),
        imu: IMU.diagnostic(cfg::IMU_PERIOD_MS * 5, Sensor::Imu).into(),
        barometer: BAROMETER
            .diagnostic(cfg::BAROMETER_PERIOD_MS * 3, Sensor::Barometer)
            .into(),
        battery: BATTERY
            .diagnostic(cfg::BATTERY_PERIOD_MS * 3, Sensor::Battery)
            .into(),
    }
}

/// One coherent bias-corrected sample in the right-positive steering frame.
pub fn steering_sample() -> Option<(u64, f32, f32)> {
    IMU.0.lock(|cell| {
        let (at, Some((imu, Some(yaw))), true) = (*cell.borrow())? else {
            return None;
        };
        let rate = imu.gyro_dps[2];
        let sign = crate::config::navigation::RIGHT_YAW_SIGN;
        if at.elapsed().as_millis() >= cfg::IMU_PERIOD_MS * 5
            || !rate.is_finite()
            || !yaw.is_finite()
            || sign.abs() != 1.0
        {
            return None;
        }
        Some((at.as_micros(), yaw * sign, rate * sign))
    })
}
