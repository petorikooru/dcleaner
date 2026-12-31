//! Active-high MOSFET switch. No physical fan speed feedback is available.
use crate::{actuators::control, config::actuators as cfg};
use dcleaning::actuator_fsm::{transition, Event, State};
use embassy_time::Timer;
use esp_hal::gpio::Output;

#[embassy_executor::task]
pub async fn run(mut gate: Output<'static>) {
    gate.set_low();
    let mut state = State::Starting;
    state = transition(state, Event::Initialized).unwrap_or(State::Fault);
    control::status(false, state);
    loop {
        let requested = control::current().is_some_and(|lease| lease.blower);
        match (state, requested) {
            (State::Idle, true) => {
                gate.set_high();
                state = transition(state, Event::Start).unwrap_or(State::Fault);
            }
            (State::Active, false) => {
                gate.set_low();
                state = transition(state, Event::Stop).unwrap_or(State::Fault);
            }
            _ => {}
        }
        if state == State::Fault {
            gate.set_low();
        }
        control::status(false, state);
        Timer::after_millis(cfg::POLL_MS).await;
    }
}
