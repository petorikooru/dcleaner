//! Autonomous command admission and replay protection. START, PAUSE and RESUME stay rejected without a clock.

use heapless::String;
use serde::{Deserialize, Serialize};

pub const MAX_COMMAND_BYTES: usize = 512;
pub const ID_CAPACITY: usize = 48;
pub const RECENT_IDS: usize = 32;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Command {
    Start,
    Stop,
    Pause,
    Resume,
    OtaUpdate,
}

#[derive(Deserialize)]
struct WireCommand<'a> {
    command: Command,
    #[serde(borrow, alias = "task_id")]
    command_id: &'a str,
    timestamp: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Reason {
    HardwareNotReady,
    ClockUnsynchronized,
    TimestampRequired,
    TimestampOutOfWindow,
    DuplicateId,
    InvalidCommand,
    StopRequest,
    SupervisedTest,
    PickupInterlock,
    OperatorPause,
    ManualDrive,
}

#[derive(Clone, Debug, Serialize)]
pub struct Outcome {
    pub event: &'static str,
    pub state: &'static str,
    pub reason: Reason,
    // An invalid or absent ID is represented by null.
    pub command_id: Option<String<48>>,
}

pub struct Controller {
    ids: [String<ID_CAPACITY>; RECENT_IDS],
    next: usize,
    reason: Reason,
}

impl Default for Controller {
    fn default() -> Self {
        Self::new()
    }
}

impl Controller {
    pub fn new() -> Self {
        Self {
            ids: core::array::from_fn(|_| String::new()),
            next: 0,
            reason: Reason::HardwareNotReady,
        }
    }

    pub const fn state(&self) -> &'static str {
        "NOT_READY"
    }

    pub const fn reason(&self) -> Reason {
        self.reason
    }

    /// STOP is accepted as a logical request, never as proof of physical stop.
    /// The MQTT application separately dispatches the actuator stop request.
    pub fn handle(&mut self, payload: &[u8], now: Option<u64>) -> Outcome {
        let invalid = Outcome {
            event: "COMMAND_REJECTED",
            state: self.state(),
            reason: Reason::InvalidCommand,
            command_id: None,
        };
        if payload.len() > MAX_COMMAND_BYTES {
            return invalid;
        }
        let Ok((command, used)) = serde_json_core::from_slice::<WireCommand<'_>>(payload) else {
            return invalid;
        };
        if payload[used..]
            .iter()
            .any(|byte| !byte.is_ascii_whitespace())
            || command.command_id.is_empty()
            || command.command_id.len() > ID_CAPACITY
            || !command
                .command_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return invalid;
        }
        let mut id = String::new();
        if id.push_str(command.command_id).is_err() {
            return invalid;
        }

        let mut result = Outcome {
            event: "COMMAND_REJECTED",
            state: self.state(),
            reason: Reason::HardwareNotReady,
            command_id: Some(id.clone()),
        };
        if command.command == Command::Stop {
            self.reason = Reason::StopRequest;
            result.event = "COMMAND_ACCEPTED";
            result.reason = self.reason;
            return result;
        }
        if self.ids.iter().any(|previous| previous == &id) {
            result.reason = Reason::DuplicateId;
            return result;
        }
        self.ids[self.next] = id;
        self.next = (self.next + 1) % RECENT_IDS;

        if matches!(
            command.command,
            Command::Start | Command::Resume | Command::OtaUpdate
        ) {
            result.reason = match (command.timestamp, now) {
                (None, _) => Reason::TimestampRequired,
                (_, None) => Reason::ClockUnsynchronized,
                (Some(timestamp), Some(now)) if timestamp.abs_diff(now) > 30 => {
                    Reason::TimestampOutOfWindow
                }
                _ => Reason::HardwareNotReady,
            };
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_is_idempotent_and_alias_works() {
        let mut controller = Controller::new();
        for _ in 0..2 {
            let result = controller.handle(br#"{"command":"STOP","task_id":"stop-1"}"#, None);
            assert_eq!(result.event, "COMMAND_ACCEPTED");
        }
    }

    #[test]
    fn clock_and_replay_fail_closed() {
        let mut controller = Controller::new();
        let command = br#"{"command":"START","command_id":"start-1","timestamp":123}"#;
        assert_eq!(
            controller.handle(command, None).reason,
            Reason::ClockUnsynchronized
        );
        assert_eq!(
            controller.handle(command, Some(123)).reason,
            Reason::DuplicateId
        );
        let stale = br#"{"command":"RESUME","command_id":"resume-1","timestamp":90}"#;
        assert_eq!(
            controller.handle(stale, Some(123)).reason,
            Reason::TimestampOutOfWindow
        );
        let fresh = br#"{"command":"RESUME","command_id":"resume-2","timestamp":123}"#;
        assert_eq!(
            controller.handle(fresh, Some(123)).reason,
            Reason::HardwareNotReady
        );
    }

    #[test]
    fn rejects_invalid() {
        let mut controller = Controller::new();
        for payload in [
            &br#"{"command":"STOP","command_id":"bad/id"}"#[..],
            &br#"{"command":"STOP","command_id":"a"} {}"#[..],
            &br#"{"command":"STOP","command_id":"a","task_id":"b"}"#[..],
        ] {
            assert_eq!(
                controller.handle(payload, None).reason,
                Reason::InvalidCommand
            );
        }
        assert_eq!(
            controller.handle(&[b' '; 513], None).reason,
            Reason::InvalidCommand
        );
    }
}
