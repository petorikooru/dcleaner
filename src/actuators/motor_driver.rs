//! DRV8833 owns four hardware LEDC PWM channels and sleep/fault GPIOs.
//! Faults latch until reset. A new lease requires both motors to be off.
use embassy_time::Timer;
use esp_hal::{
    gpio::{AnyPin, DriveMode, Input, Output},
    ledc::{channel::{self, ChannelIFace}, timer::{self, TimerIFace}, Ledc, LowSpeed, LSGlobalClkSource},
    peripherals::LEDC, time::Rate,
};
use dcleaning::actuator_fsm::{duty_pair, transition, Event, State};
use crate::{actuators::control, config::actuators as cfg};

#[embassy_executor::task]
pub async fn run(
    peripheral: LEDC<'static>, ain1: AnyPin<'static>, ain2: AnyPin<'static>,
    bin1: AnyPin<'static>, bin2: AnyPin<'static>,
    mut sleep: Output<'static>, fault: Input<'static>,
) {
    sleep.set_low();
    let mut ledc = Ledc::new(peripheral);
    ledc.set_global_slow_clock(LSGlobalClkSource::APBClk);
    let mut pwm_timer = ledc.timer::<LowSpeed>(timer::Number::Timer0);
    if pwm_timer.configure(timer::config::Config {
        duty: timer::config::Duty::Duty10Bit,
        clock_source: timer::LSClockSource::APBClk,
        frequency: Rate::from_hz(cfg::PWM_HZ),
    }).is_err() {
        control::status(true, State::Fault);
        hold_disabled(&mut sleep).await;
    }
    let mut a1 = ledc.channel(channel::Number::Channel0, ain1);
    let mut a2 = ledc.channel(channel::Number::Channel1, ain2);
    let mut b1 = ledc.channel(channel::Number::Channel2, bin1);
    let mut b2 = ledc.channel(channel::Number::Channel3, bin2);
    let channels = [&mut a1, &mut a2, &mut b1, &mut b2];
    for ch in channels {
        if ch.configure(channel::config::Config {
            timer: &pwm_timer, duty_pct: 0, drive_mode: DriveMode::PushPull,
        }).is_err() {
            control::status(true, State::Fault);
            hold_disabled(&mut sleep).await;
        }
    }
    let channels = [&a1, &a2, &b1, &b2];
    let mut state = transition(State::Starting, Event::Initialized).unwrap_or(State::Fault);
    control::status(true, state);
    loop {
        let requested = control::current().filter(|l| l.left != 0 || l.right != 0);
        match (state, requested) {
            (State::Idle, Some(lease)) => {
                // nSLEEP stays low while configuring duty. No reversal while active.
                let a = duty_pair(lease.left, cfg::MAX_DUTY_PERCENT);
                let b = duty_pair(lease.right, cfg::MAX_DUTY_PERCENT);
                if let (Some((a1, a2)), Some((b1, b2))) = (a, b) {
                    if channels.iter().zip([a1, a2, b1, b2])
                        .all(|(ch, duty)| ch.set_duty(duty).is_ok()) {
                        if control::current().is_some() {
                            state = transition(state, Event::Start).unwrap_or(State::Fault);
                            control::status(true, state);
                            sleep.set_high();
                            // TI requires wake-up delay before checking fault.
                            Timer::after_millis(cfg::WAKE_MS).await;
                            if fault.is_low() { state = State::Fault; }
                            else if control::current().is_none() {
                                state = transition(state, Event::Stop).unwrap_or(State::Fault);
                            }
                        }
                    } else { state = State::Fault; }
                } else { state = State::Fault; }
            }
            (State::Active, _) if fault.is_low() => state = State::Fault,
            (State::Active, None) => {
                sleep.set_low();
                state = transition(state, Event::Stop).unwrap_or(State::Fault);
            }
            _ => {}
        }
        if state != State::Active {
            sleep.set_low();
            for ch in channels {
                if ch.set_duty(0).is_err() { state = State::Fault; }
            }
        }
        if state == State::Fault {
            esp_println::println!("DRV8833 fault latched; outputs disabled");
            control::status(true, state);
            hold_disabled(&mut sleep).await;
        }
        control::status(true, state);
        Timer::after_millis(cfg::POLL_MS).await;
    }
}

/// Retain GPIO ownership after a latched fault rather than floating nSLEEP.
async fn hold_disabled(sleep: &mut Output<'static>) -> ! {
    sleep.set_low();
    loop {
        Timer::after_secs(1).await;
    }
}
