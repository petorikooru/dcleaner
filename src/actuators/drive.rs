//! MQTT-session-local manual drive token rotation. GPIO remains in motor task.
use crate::{
    actuators::control,
    config::{drive as cfg, navigation as nav},
};
use dcleaning::{domain::steering::MIN_DUTY, drive_fsm::Direction, ota_protocol::nonce_hex};
use embassy_time::{Duration, Instant};
use heapless::String;

enum State {
    Idle,
    Prepared {
        token: String<32>,
        deadline: Instant,
        epoch: u32,
    },
    Driving {
        token: String<32>,
        duties: (i8, i8),
        epoch: u32,
    },
}

pub struct Session {
    state: State,
}
impl Session {
    pub const fn new() -> Self {
        Self { state: State::Idle }
    }
    pub fn clear(&mut self) {
        self.state = State::Idle;
    }

    fn nonce() -> String<32> {
        let mut bytes = [0u8; 16];
        for part in bytes.chunks_exact_mut(4) {
            part.copy_from_slice(&esp_hal::rng::Rng::new().random().to_le_bytes());
        }
        nonce_hex(&bytes)
    }

    pub fn prepare(&mut self) -> Option<String<32>> {
        if !control::drive_ready() {
            self.clear();
            if control::drive_active() {
                control::stop();
            }
            return None;
        }
        let token = Self::nonce();
        self.state = State::Prepared {
            token: token.clone(),
            deadline: Instant::now() + Duration::from_millis(cfg::CHALLENGE_MS),
            epoch: control::drive_epoch(),
        };
        Some(token)
    }

    /// Consume the previous token even on rejection. An expired lease cannot
    /// be restarted by a delayed renewal. The next token is issued only on success.
    pub fn step(
        &mut self,
        renew: bool,
        nonce: Option<&str>,
        direction: Option<&str>,
        duty: Option<u8>,
    ) -> Option<String<32>> {
        let previous = core::mem::replace(&mut self.state, State::Idle);
        let result = (|| {
            let direction = Direction::parse(direction?)?;
            // Raise low requests to the stall limit. Zero is still rejected.
            let duty = duty.filter(|d| *d > 0)?.max(MIN_DUTY);
            let (l, r) =
                direction.duties(duty, cfg::MAX_DUTY, cfg::ALLOW_REVERSE, cfg::ALLOW_TURNS)?;
            if !matches!(nav::LEFT_POLARITY, -1 | 1) || !matches!(nav::RIGHT_POLARITY, -1 | 1) {
                return None;
            }
            let duties = (l * nav::LEFT_POLARITY, r * nav::RIGHT_POLARITY);
            let epoch = match previous {
                State::Prepared {
                    token,
                    deadline,
                    epoch,
                } if !renew && Instant::now() < deadline && nonce == Some(token.as_str()) => epoch,
                State::Driving {
                    token,
                    duties: old,
                    epoch,
                } if renew && nonce == Some(token.as_str()) && old == duties => epoch,
                _ => return None,
            };
            if !control::drive(duties.0, duties.1, renew, epoch) {
                return None;
            }
            let token = Self::nonce();
            self.state = State::Driving {
                token: token.clone(),
                duties,
                epoch,
            };
            Some(token)
        })();
        if result.is_none() && control::drive_active() {
            control::stop();
        }
        result
    }
}
