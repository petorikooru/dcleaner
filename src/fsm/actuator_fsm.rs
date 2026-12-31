//! Pure actuator command validation and lifecycle transitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Starting,
    Idle,
    Active,
    Fault,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Initialized,
    Start,
    Stop,
    Failure,
}

pub const fn transition(state: State, event: Event) -> Option<State> {
    match (state, event) {
        (_, Event::Failure) => Some(State::Fault),
        (State::Starting, Event::Initialized) => Some(State::Idle),
        (State::Idle, Event::Start) => Some(State::Active),
        (State::Active | State::Idle, Event::Stop) => Some(State::Idle),
        _ => None,
    }
}

/// Forward/reverse PWM pair; never energize both bridge inputs together.
pub fn duty_pair(speed: i8, limit: u8) -> Option<(u8, u8)> {
    let magnitude = speed.unsigned_abs();
    if magnitude > limit || magnitude > 100 {
        return None;
    }
    Some(if speed < 0 {
        (0, magnitude)
    } else {
        (magnitude, 0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directions_and_limits() {
        assert_eq!(duty_pair(30, 30), Some((30, 0)));
        assert_eq!(duty_pair(-30, 30), Some((0, 30)));
        assert_eq!(duty_pair(0, 30), Some((0, 0)));
        assert_eq!(duty_pair(-128, 30), None);
        assert_eq!(duty_pair(31, 30), None);
    }
    #[test]
    fn lifecycle() {
        assert_eq!(
            transition(State::Starting, Event::Initialized),
            Some(State::Idle)
        );
        assert_eq!(transition(State::Starting, Event::Start), None);
        assert_eq!(transition(State::Idle, Event::Start), Some(State::Active));
        assert_eq!(transition(State::Active, Event::Start), None);
        assert_eq!(transition(State::Active, Event::Stop), Some(State::Idle));
        assert_eq!(
            transition(State::Active, Event::Failure),
            Some(State::Fault)
        );
        assert_eq!(transition(State::Fault, Event::Start), None);
        assert_eq!(transition(State::Fault, Event::Stop), None);
    }
}
