//! LED driver lifecycle and status selection. Colors are advisory, not
//! independently verified physical output or safety-rated indicators.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Indicator {
    Boot,
    Connecting,
    Provisioning,
    Running,
    Updating,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LedState {
    Pending,
    Holding,
    Fault,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LedEvent {
    Requested,
    Sent,
    Failed,
    Retry,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidTransition;

pub fn transition(state: LedState, event: LedEvent) -> Result<LedState, InvalidTransition> {
    match (state, event) {
        (LedState::Pending, LedEvent::Sent) => Ok(LedState::Holding),
        (LedState::Pending, LedEvent::Failed) => Ok(LedState::Fault),
        (LedState::Holding, LedEvent::Requested) => Ok(LedState::Pending),
        (LedState::Fault, LedEvent::Retry) => Ok(LedState::Pending),
        _ => Err(InvalidTransition),
    }
}

/// Critical faults win over update; sensor faults matter during normal
/// operation but do not hide an ongoing update.
pub fn select_indicator(
    core_fault: bool,
    core_ready: bool,
    updating: bool,
    sensor_fault: bool,
    sensors_ready: bool,
) -> Indicator {
    if core_fault {
        Indicator::Error
    } else if updating {
        Indicator::Updating
    } else if sensor_fault {
        Indicator::Error
    } else if core_ready && sensors_ready {
        Indicator::Running
    } else {
        Indicator::Connecting
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transitions() {
        assert_eq!(
            transition(LedState::Pending, LedEvent::Sent),
            Ok(LedState::Holding)
        );
        assert_eq!(
            transition(LedState::Holding, LedEvent::Requested),
            Ok(LedState::Pending)
        );
        assert_eq!(
            transition(LedState::Pending, LedEvent::Failed),
            Ok(LedState::Fault)
        );
        assert_eq!(
            transition(LedState::Fault, LedEvent::Retry),
            Ok(LedState::Pending)
        );
        assert_eq!(
            transition(LedState::Holding, LedEvent::Sent),
            Err(InvalidTransition)
        );
    }
    #[test]
    fn priorities() {
        assert_eq!(
            select_indicator(true, true, true, false, true),
            Indicator::Error
        );
        assert_eq!(
            select_indicator(false, true, true, true, false),
            Indicator::Updating
        );
        assert_eq!(
            select_indicator(false, true, false, true, false),
            Indicator::Error
        );
        assert_eq!(
            select_indicator(false, true, false, false, true),
            Indicator::Running
        );
        assert_eq!(
            select_indicator(false, false, false, false, true),
            Indicator::Connecting
        );
    }
}
