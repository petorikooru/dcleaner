//! Calibrated ADC1 battery voltage. This is pack telemetry, not cell protection.
use super::{fail, Sensor, BATTERY};
use crate::config::sensors as cfg;
use dcleaning::sensor_math::battery_voltage;
use embassy_time::{with_timeout, Duration, Timer};
use esp_hal::{
    analog::adc::{Adc, AdcCalCurve, AdcConfig, Attenuation},
    peripherals::ADC1,
};

enum Fail {
    Adc,
    Range(u16),
    Convert,
}

#[embassy_executor::task]
pub async fn run(adc: ADC1<'static>, input: crate::config::hardware::BatteryPin) {
    let full_adc_mv = 16_800.0 * cfg::BATTERY_R_BOTTOM_OHM as f32
        / (cfg::BATTERY_R_TOP_OHM as f32 + cfg::BATTERY_R_BOTTOM_OHM as f32);
    if cfg::BATTERY_R_TOP_OHM == 0
        || cfg::BATTERY_R_BOTTOM_OHM == 0
        || !(0.0..=2900.0).contains(&full_adc_mv)
        || cfg::BATTERY_SAMPLES == 0
    {
        fail(
            Sensor::Battery,
            format_args!("divider configuration invalid"),
        );
        return;
    }
    let mut config = AdcConfig::new();
    let mut pin = config.enable_pin_with_cal::<_, AdcCalCurve<_>>(input, Attenuation::_11dB);
    let mut adc = Adc::new(adc, config);
    loop {
        let result = with_timeout(Duration::from_millis(200), async {
            let mut sum = 0u64;
            for _ in 0..cfg::BATTERY_SAMPLES {
                let mv = loop {
                    match adc.read_oneshot(&mut pin) {
                        Ok(value) => break value,
                        Err(nb::Error::WouldBlock) => Timer::after_millis(1).await,
                        Err(nb::Error::Other(_)) => return Err(Fail::Adc),
                    }
                };
                if mv > cfg::BATTERY_ADC_MAX_MV {
                    return Err(Fail::Range(mv));
                }
                sum += u64::from(mv);
                Timer::after_millis(2).await;
            }
            battery_voltage(
                sum as f32 / cfg::BATTERY_SAMPLES as f32,
                cfg::BATTERY_R_TOP_OHM,
                cfg::BATTERY_R_BOTTOM_OHM,
                cfg::BATTERY_GAIN,
                cfg::BATTERY_OFFSET_V,
            )
            .ok_or(Fail::Convert)
        })
        .await;
        match result {
            Ok(Ok(volts)) => BATTERY.set(Some(volts)),
            other => {
                BATTERY.set(None);
                match other {
                    Ok(Err(Fail::Adc)) => fail(Sensor::Battery, format_args!("ADC read error")),
                    Ok(Err(Fail::Range(mv))) => fail(
                        Sensor::Battery,
                        format_args!(
                            "ADC {} mV > {} mV max: pin floating/unwired or divider wrong",
                            mv,
                            cfg::BATTERY_ADC_MAX_MV
                        ),
                    ),
                    Ok(Err(Fail::Convert)) => {
                        fail(Sensor::Battery, format_args!("voltage out of 0-20 V range"))
                    }
                    _ => fail(Sensor::Battery, format_args!("ADC sampling timed out")),
                }
            }
        }
        Timer::after_millis(cfg::BATTERY_PERIOD_MS).await;
    }
}
