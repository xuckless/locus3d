//! The engine process's life as the editor sees it: one value, and one table of what changes it.

use std::time::Duration;

/// How a process that is there fails to go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuck {
    /// It gives no sign of life at all.
    Frozen,
    /// It lives, and has begun no frame and no tick for long: hard work, or an endless loop. Nobody can tell which.
    Busy,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Life {
    /// The process runs and has not said it is ready.
    Starting,
    Running,
    /// Stuck for longer than [`Life::stuck`] allows. The person is asked what to do.
    NotResponding(Stuck),
    /// The person chose to wait.
    WaitedFor,
    /// Why, for a person.
    Ended(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Happening {
    /// It takes commands.
    Ready,
    /// It goes on.
    Heard,
    /// It does not.
    Silence(Stuck),
    /// The person gives it more time.
    Wait,
    /// The process is gone, or never came. Why, for a person.
    Gone(String),
    /// The person asked for a new process. The old one, if any, is killed.
    Restart,
}

impl Life {
    /// Every transition is a row here; `None` leaves the life as it is. New behaviour is a new row, not a flag elsewhere.
    pub fn next(&self, happening: Happening) -> Option<Self> {
        use {Happening::*, Life::*};
        match (self, happening) {
            (Starting, Ready) => Some(Running),
            (Starting | Running, Silence(how)) => Some(NotResponding(how)),
            (NotResponding(before), Silence(how)) if *before != how => Some(NotResponding(how)),
            (NotResponding(_), Wait) => Some(WaitedFor),
            (NotResponding(_) | WaitedFor, Ready | Heard) => Some(Running),
            (Starting | Running | NotResponding(_) | WaitedFor, Gone(why)) => Some(Ended(why)),
            (NotResponding(_) | WaitedFor | Ended(_), Restart) => Some(Starting),
            // A start says things before it is ready. The rest is news of what is already so, or of a process that is
            // no longer ours.
            (Starting, Heard | Wait | Restart)
            | (Running, Ready | Heard | Wait | Restart)
            | (NotResponding(_), Silence(_))
            | (WaitedFor, Silence(_) | Wait)
            | (Ended(_), Ready | Heard | Silence(_) | Wait | Gone(_)) => None,
        }
    }

    /// Whether it is stuck, when it was last heard `heard` ago and last began a frame or a tick `moved` ago. A start compiles
    /// shaders and loads the scene first.
    pub fn stuck(&self, heard: Duration, moved: Duration) -> Option<Stuck> {
        let (silent, idle) = match self {
            Self::Starting => (30, 120),
            _ => (3, 30),
        };
        if heard > Duration::from_secs(silent) {
            Some(Stuck::Frozen)
        } else if moved > Duration::from_secs(idle) {
            Some(Stuck::Busy)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Happening::*, Life::*, Stuck::*, *};

    #[test]
    fn every_state_and_happening() {
        let gone = || Gone("signal 9".into());
        let ended = || Ended("signal 9".into());
        let rows = [
            (Starting, Ready, Some(Running)),
            (Starting, Heard, None),
            (Starting, Silence(Frozen), Some(NotResponding(Frozen))),
            (Starting, Wait, None),
            (Starting, gone(), Some(ended())),
            (Starting, Restart, None),
            (Running, Ready, None),
            (Running, Heard, None),
            (Running, Silence(Busy), Some(NotResponding(Busy))),
            (Running, Wait, None),
            (Running, gone(), Some(ended())),
            (Running, Restart, None),
            (NotResponding(Frozen), Ready, Some(Running)),
            (NotResponding(Busy), Heard, Some(Running)),
            (NotResponding(Busy), Silence(Busy), None),
            (
                NotResponding(Frozen),
                Silence(Busy),
                Some(NotResponding(Busy)),
            ),
            (NotResponding(Busy), Wait, Some(WaitedFor)),
            (NotResponding(Frozen), gone(), Some(ended())),
            (NotResponding(Frozen), Restart, Some(Starting)),
            (WaitedFor, Ready, Some(Running)),
            (WaitedFor, Heard, Some(Running)),
            (WaitedFor, Silence(Frozen), None),
            (WaitedFor, Wait, None),
            (WaitedFor, gone(), Some(ended())),
            (WaitedFor, Restart, Some(Starting)),
            (ended(), Ready, None),
            (ended(), Heard, None),
            (ended(), Silence(Frozen), None),
            (ended(), Wait, None),
            (ended(), Gone("a later reason".into()), None),
            (ended(), Restart, Some(Starting)),
        ];
        for (life, happening, expected) in rows {
            let name = format!("{life:?} on {happening:?}");
            assert_eq!(life.next(happening), expected, "{name}");
        }
    }

    #[test]
    fn silence_is_not_long_work() {
        // Seconds since it was heard, and since it began a frame or a tick.
        let rows = [
            (Running, 0, 0, None),
            (Running, 1, 20, None),
            (Running, 1, 31, Some(Busy)),
            (Running, 4, 4, Some(Frozen)),
            (Running, 40, 40, Some(Frozen)),
            (Starting, 20, 60, None),
            (Starting, 31, 31, Some(Frozen)),
        ];
        for (life, heard, moved, expected) in rows {
            let ago = Duration::from_secs;
            assert_eq!(
                life.stuck(ago(heard), ago(moved)),
                expected,
                "{life:?} {heard} {moved}"
            );
        }
    }
}
