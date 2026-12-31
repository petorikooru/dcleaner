//! Session-local, single-use challenge for bounded bench tests.
//! No trusted Unix clock is required; normal START/RESUME remain fail-closed.
use crate::{actuators::control, config::actuators as cfg};
use dcleaning::ota_protocol::{nonce_hex, valid_id};
use embassy_time::{Duration, Instant};
use heapless::String;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct Wire<'a> {
    command: &'a str,
    command_id: &'a str,
    nonce: Option<&'a str>,
    left: Option<i8>,
    right: Option<i8>,
    blower: Option<bool>,
    duration_ms: Option<u16>,
    direction: Option<&'a str>,
    duty: Option<u8>,
}

#[derive(Serialize)]
pub struct Reply {
    event: &'static str,
    command_id: String<48>,
    reason: &'static str,
    nonce: Option<String<32>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bench,
    Clean,
    Resume,
}

pub struct Controller {
    challenge: Option<(String<32>, Instant, Kind)>,
    blocked: bool,
    drive: crate::actuators::drive::Session,
}

impl Controller {
    pub const fn new() -> Self {
        Self {
            challenge: None,
            blocked: false,
            drive: crate::actuators::drive::Session::new(),
        }
    }

    pub fn stop(&mut self) {
        self.challenge = None;
        self.drive.clear();
        crate::navigation::stop();
        control::stop();
    }

    /// No more tests during this MQTT session after OTA begins.
    pub fn block(&mut self) {
        self.stop();
        self.blocked = true;
    }

    pub fn handle(&mut self, bytes: &[u8]) -> Option<Reply> {
        let (cmd, used) = serde_json_core::from_slice::<Wire<'_>>(bytes).ok()?;
        // Read-only query; do not consume challenges, stop sessions, clear
        // faults, reset cooldowns, or change actuator/navigation state.
        if cmd.command == "READY_CHECK" {
            let mut reply = Reply {
                event: "READY_STATUS",
                command_id: String::new(),
                reason: "INVALID_COMMAND",
                nonce: None,
            };
            if bytes.len() > 512
                || !valid_id(cmd.command_id)
                || bytes[used..].iter().any(|b| !b.is_ascii_whitespace())
            {
                return Some(reply);
            }
            if reply.command_id.push_str(cmd.command_id).is_err() {
                return Some(reply);
            }
            reply.reason = if self.blocked {
                "OTA_BLOCKED"
            } else {
                crate::navigation::readiness_reason()
            };
            return Some(reply);
        }
        if matches!(
            cmd.command,
            "MANUAL_PREPARE" | "MANUAL_START" | "MANUAL_RENEW" | "CLEAN_PAUSE"
        ) {
            let pause = cmd.command == "CLEAN_PAUSE";
            let mut reply = Reply {
                event: if pause {
                    "CLEAN_REJECTED"
                } else {
                    "MANUAL_REJECTED"
                },
                command_id: String::new(),
                reason: "INVALID_COMMAND",
                nonce: None,
            };
            if bytes.len() > 512
                || !valid_id(cmd.command_id)
                || bytes[used..].iter().any(|b| !b.is_ascii_whitespace())
            {
                return Some(reply);
            }
            if reply.command_id.push_str(cmd.command_id).is_err() {
                return Some(reply);
            }
            if self.blocked {
                reply.reason = "OTA_BLOCKED";
                return Some(reply);
            }
            self.challenge = None;
            if pause {
                self.drive.clear();
                if crate::navigation::operator_pause() {
                    reply.event = "CLEAN_PAUSE_ACCEPTED";
                    reply.reason = "OPERATOR_PAUSE";
                } else {
                    reply.reason = "NO_ACTIVE_CLEANING";
                }
                return Some(reply);
            }
            let token = match cmd.command {
                "MANUAL_PREPARE" => self.drive.prepare(),
                "MANUAL_START" | "MANUAL_RENEW" => self.drive.step(
                    cmd.command == "MANUAL_RENEW",
                    cmd.nonce,
                    cmd.direction,
                    cmd.duty,
                ),
                _ => None,
            };
            if let Some(token) = token {
                reply.event = if cmd.command == "MANUAL_PREPARE" {
                    "MANUAL_CHALLENGE"
                } else {
                    "MANUAL_ACCEPTED"
                };
                reply.reason = if cmd.command == "MANUAL_PREPARE" {
                    "READY"
                } else {
                    "BOUNDED_LEASE"
                };
                reply.nonce = Some(token);
            } else {
                reply.reason = "DISABLED_BUSY_UNSAFE_OR_EXPIRED";
            }
            return Some(reply);
        }
        let kind = match cmd.command {
            "ACTUATOR_PREPARE" | "ACTUATOR_TEST" => Kind::Bench,
            "CLEAN_PREPARE" | "CLEAN_TEST" => Kind::Clean,
            "CLEAN_RESUME_PREPARE" | "CLEAN_RESUME" => Kind::Resume,
            _ => return None,
        };
        self.drive.clear();
        let cleaning = kind != Kind::Bench;
        let mut reply = Reply {
            event: if cleaning {
                "CLEAN_REJECTED"
            } else {
                "ACTUATOR_REJECTED"
            },
            command_id: String::new(),
            reason: "INVALID_COMMAND",
            nonce: None,
        };
        if bytes.len() > 512
            || !valid_id(cmd.command_id)
            || bytes[used..].iter().any(|b| !b.is_ascii_whitespace())
        {
            return Some(reply);
        }
        if reply.command_id.push_str(cmd.command_id).is_err() {
            return Some(reply);
        }
        let available = match kind {
            Kind::Bench => {
                !crate::navigation::active() && cfg::BENCH_ENABLED && !crate::lift::blocked()
            }
            Kind::Clean => crate::navigation::ready(),
            Kind::Resume => crate::navigation::resume_ready(),
        };
        if self.blocked || !available || !control::outputs_disabled() || control::faulted() {
            self.challenge = None;
            reply.reason = if cleaning {
                "NAVIGATION_DISABLED_BUSY_OR_SENSOR_FAULT"
            } else {
                "BENCH_DISABLED_BUSY_OR_FAULT"
            };
            return Some(reply);
        }
        if matches!(
            cmd.command,
            "ACTUATOR_PREPARE" | "CLEAN_PREPARE" | "CLEAN_RESUME_PREPARE"
        ) {
            let mut random = [0u8; 16];
            for part in random.chunks_exact_mut(4) {
                part.copy_from_slice(&esp_hal::rng::Rng::new().random().to_le_bytes());
            }
            let nonce = nonce_hex(&random);
            self.challenge = Some((
                nonce.clone(),
                Instant::now() + Duration::from_secs(10),
                kind,
            ));
            reply.event = match kind {
                Kind::Bench => "ACTUATOR_CHALLENGE",
                Kind::Clean => "CLEAN_CHALLENGE",
                Kind::Resume => "CLEAN_RESUME_CHALLENGE",
            };
            reply.reason = "READY";
            reply.nonce = Some(nonce);
        } else {
            let valid = self
                .challenge
                .take()
                .is_some_and(|(nonce, deadline, issued_kind)| {
                    issued_kind == kind
                        && cmd.nonce == Some(nonce.as_str())
                        && Instant::now() < deadline
                });
            if !valid {
                reply.reason = "INVALID_OR_EXPIRED_CHALLENGE";
            } else if kind == Kind::Resume {
                let operator_paused = crate::navigation::operator_paused();
                if crate::navigation::resume() {
                    reply.event = "CLEAN_RESUME_ACCEPTED";
                    reply.reason = if operator_paused {
                        "RESTART_AFTER_OPERATOR_PAUSE"
                    } else {
                        "RESTART_AFTER_PICKUP"
                    };
                } else {
                    reply.reason = "RESUME_NOT_READY";
                }
            } else if kind == Kind::Clean {
                if crate::navigation::start() {
                    reply.event = "CLEAN_TEST_ACCEPTED";
                    reply.reason = "SUPERVISED_TEST";
                } else {
                    reply.reason = "NAVIGATION_NOT_READY";
                }
            } else if let (Some(left), Some(right), Some(blower), Some(duration)) =
                (cmd.left, cmd.right, cmd.blower, cmd.duration_ms)
            {
                if control::start(left, right, blower, duration) {
                    reply.event = "ACTUATOR_TEST_ACCEPTED";
                    reply.reason = "BOUNDED_LEASE";
                } else {
                    reply.reason = "INVALID_OR_BUSY";
                }
            }
        }
        Some(reply)
    }
}
