//! Pure manual direction admission. Neither PWM nor IMU measures displacement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Backward,
    Left,
    Right,
}

impl Direction {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "FORWARD" => Some(Self::Forward),
            "BACKWARD" => Some(Self::Backward),
            "LEFT" => Some(Self::Left),
            "RIGHT" => Some(Self::Right),
            _ => None,
        }
    }
    /// Returns physical wheel duties before applying configured motor polarity.
    pub fn duties(self, duty: u8, max: u8, reverse: bool, turns: bool) -> Option<(i8, i8)> {
        if duty == 0 || duty > max || duty > 100 {
            return None;
        }
        let d = duty as i8;
        match self {
            Self::Forward => Some((d, d)),
            Self::Backward if reverse => Some((-d, -d)),
            Self::Left if turns => Some((-d, d)),
            Self::Right if turns => Some((d, -d)),
            _ => None,
        }
    }
}

/// A renewal may only extend an unexpired lease for an identical command.
/// Never interpret a renewal as a fresh start or an active reversal.
pub fn can_renew(now: u64, expiry: u64, previous: (i8, i8), next: (i8, i8)) -> bool {
    now < expiry && previous == next
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits_and_directions() {
        assert_eq!(
            Direction::Forward.duties(20, 20, false, false),
            Some((20, 20))
        );
        assert_eq!(Direction::Forward.duties(0, 20, true, true), None);
        assert_eq!(Direction::Forward.duties(21, 20, true, true), None);
        assert_eq!(Direction::Forward.duties(255, 255, true, true), None);
        assert_eq!(Direction::Backward.duties(10, 20, false, true), None);
        assert_eq!(Direction::Left.duties(10, 20, true, false), None);
        assert_eq!(Direction::Right.duties(10, 20, true, true), Some((10, -10)));
        assert_eq!(Direction::parse("STOP"), None);
    }
    #[test]
    fn renew_requires_live_unchanged_lease() {
        assert!(can_renew(99, 100, (10, 10), (10, 10)));
        assert!(!can_renew(100, 100, (10, 10), (10, 10)));
        assert!(!can_renew(99, 100, (10, 10), (-10, -10)));
        assert!(!can_renew(99, 100, (10, 10), (20, 20)));
    }
}
