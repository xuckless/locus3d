//! The engine process's life as the editor sees it: one value, and one table of what changes it.

use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub enum Life {
    /// The process runs and has not said it is ready.
    Starting,
    Running,
    /// Alive, and silent for longer than [`Life::patience`].
    NotResponding,
    /// Why, for a person.
    Ended(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Happening {
    /// It takes commands.
    Ready,
    /// It has been heard from within its patience.
    Heard,
    /// It has not.
    Silence,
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
            (Starting | Running, Silence) => Some(NotResponding),
            (NotResponding, Ready | Heard) => Some(Running),
            (Starting | Running | NotResponding, Gone(why)) => Some(Ended(why)),
            (NotResponding | Ended(_), Restart) => Some(Starting),
            // A start says things before it is ready. The rest is news of what is already so, or of a process that is
            // no longer ours.
            (Starting, Heard | Restart)
            | (Running, Ready | Heard | Restart)
            | (NotResponding, Silence)
            | (Ended(_), Ready | Heard | Silence | Gone(_)) => None,
        }
    }

    /// How long it may say nothing. A start compiles shaders and loads the scene first.
    pub fn patience(&self) -> Duration {
        match self {
            Self::Starting => Duration::from_secs(30),
            Self::Running | Self::NotResponding | Self::Ended(_) => Duration::from_secs(3),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Happening::*, Life::*};

    #[test]
    fn every_state_and_happening() {
        let gone = || Gone("signal 9".into());
        let ended = || Ended("signal 9".into());
        let rows = [
            (Starting, Ready, Some(Running)),
            (Starting, Heard, None),
            (Starting, Silence, Some(NotResponding)),
            (Starting, gone(), Some(ended())),
            (Starting, Restart, None),
            (Running, Ready, None),
            (Running, Heard, None),
            (Running, Silence, Some(NotResponding)),
            (Running, gone(), Some(ended())),
            (Running, Restart, None),
            (NotResponding, Ready, Some(Running)),
            (NotResponding, Heard, Some(Running)),
            (NotResponding, Silence, None),
            (NotResponding, gone(), Some(ended())),
            (NotResponding, Restart, Some(Starting)),
            (ended(), Ready, None),
            (ended(), Heard, None),
            (ended(), Silence, None),
            (ended(), Gone("a later reason".into()), None),
            (ended(), Restart, Some(Starting)),
        ];
        for (life, happening, expected) in rows {
            let name = format!("{life:?} on {happening:?}");
            assert_eq!(life.next(happening), expected, "{name}");
        }
    }
}
