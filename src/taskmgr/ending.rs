// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Ending an app (pure). One click does it: what runs in the background is
//! ended at once; an app with a window is asked to close, so it can save, and
//! when it stays, force is offered.

use super::list::Pick;

/// How long an app may take to close before force is offered.
pub const PATIENCE_MS: u64 = 1500;

/// What is being ended.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub pick: Pick,
    /// Ended together with it.
    pub also: Vec<Pick>,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// It was asked to close, or ended: waiting until it is gone.
    Closing { since_ms: u64 },
    /// It is still there.
    Staying,
    /// Windows didn't let us.
    Refused,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ending {
    pub target: Target,
    pub step: Step,
}

impl Ending {
    /// `windows` of its windows were asked to close.
    pub fn asked(target: Target, windows: usize, now_ms: u64) -> Ending {
        Ending { target, step: if windows > 0 { Step::Closing { since_ms: now_ms } } else { Step::Staying } }
    }

    /// `ended` of its processes let themselves be ended.
    pub fn forced(target: Target, ended: usize, now_ms: u64) -> Ending {
        Ending { target, step: if ended > 0 { Step::Closing { since_ms: now_ms } } else { Step::Refused } }
    }

    /// Time has passed. None: it is over.
    pub fn tick(&self, alive: bool, now_ms: u64) -> Option<Ending> {
        if !alive {
            return None;
        }
        let late = matches!(self.step, Step::Closing { since_ms } if now_ms.saturating_sub(since_ms) >= PATIENCE_MS);
        Some(Ending { step: if late { Step::Staying } else { self.step }, ..self.clone() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> Target {
        Target { pick: Pick::App("a".into()), also: Vec::new(), name: "A".into() }
    }

    #[test]
    fn an_app_gets_time_to_close_before_force_is_offered() {
        let e = Ending::asked(target(), 1, 1000);
        assert_eq!(e.tick(true, 1000 + PATIENCE_MS - 1).unwrap().step, Step::Closing { since_ms: 1000 });
        assert_eq!(e.tick(true, 1000 + PATIENCE_MS).unwrap().step, Step::Staying);
    }

    #[test]
    fn it_is_over_when_the_app_is_gone() {
        assert_eq!(Ending::asked(target(), 1, 0).tick(false, 1), None);
        assert_eq!(Ending::asked(target(), 0, 0).tick(false, 1), None, "closed late, by itself");
    }

    #[test]
    fn force_that_windows_refuses_says_so() {
        assert_eq!(Ending::forced(target(), 0, 5).step, Step::Refused);
        assert_eq!(Ending::forced(target(), 2, 5).step, Step::Closing { since_ms: 5 });
        assert_eq!(Ending::forced(target(), 0, 5).tick(true, 9999).unwrap().step, Step::Refused, "it stays readable");
    }
}
