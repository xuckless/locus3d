//! The keyboard as the engine hears it: what its keys are called there, and which of them are down.

use std::collections::BTreeMap;

use locus_view::Input;
use parallax::gpui::{Keystroke, Modifiers};

/// The keys that are not letters: GPUI's names, the key's place in Bevy's `KeyCode`, and what it means in Bevy's `Key`
/// (none: what it types). GPUI tells what a key types and not where it is (PARALLAX.md), so the places are those of a US
/// keyboard.
const KEYS: &[(&[&str], &str, Option<&str>)] = &[
    (&["1", "!"], "Digit1", None),
    (&["2", "@"], "Digit2", None),
    (&["3", "#"], "Digit3", None),
    (&["4", "$"], "Digit4", None),
    (&["5", "%"], "Digit5", None),
    (&["6", "^"], "Digit6", None),
    (&["7", "&"], "Digit7", None),
    (&["8", "*"], "Digit8", None),
    (&["9", "("], "Digit9", None),
    (&["0", ")"], "Digit0", None),
    (&["-", "_"], "Minus", None),
    (&["=", "+"], "Equal", None),
    (&["[", "{"], "BracketLeft", None),
    (&["]", "}"], "BracketRight", None),
    (&["\\", "|"], "Backslash", None),
    (&[";", ":"], "Semicolon", None),
    (&["'", "\""], "Quote", None),
    (&["`", "~"], "Backquote", None),
    (&[",", "<"], "Comma", None),
    (&[".", ">"], "Period", None),
    (&["/", "?"], "Slash", None),
    (&["space"], "Space", Some("Space")),
    (&["enter"], "Enter", Some("Enter")),
    (&["escape"], "Escape", Some("Escape")),
    (&["tab"], "Tab", Some("Tab")),
    (&["backspace"], "Backspace", Some("Backspace")),
    (&["delete"], "Delete", Some("Delete")),
    (&["insert"], "Insert", Some("Insert")),
    (&["home"], "Home", Some("Home")),
    (&["end"], "End", Some("End")),
    (&["pageup"], "PageUp", Some("PageUp")),
    (&["pagedown"], "PageDown", Some("PageDown")),
    (&["left"], "ArrowLeft", Some("ArrowLeft")),
    (&["right"], "ArrowRight", Some("ArrowRight")),
    (&["up"], "ArrowUp", Some("ArrowUp")),
    (&["down"], "ArrowDown", Some("ArrowDown")),
    (&["f1"], "F1", Some("F1")),
    (&["f2"], "F2", Some("F2")),
    (&["f3"], "F3", Some("F3")),
    (&["f4"], "F4", Some("F4")),
    (&["f5"], "F5", Some("F5")),
    (&["f6"], "F6", Some("F6")),
    (&["f7"], "F7", Some("F7")),
    (&["f8"], "F8", Some("F8")),
    (&["f9"], "F9", Some("F9")),
    (&["f10"], "F10", Some("F10")),
    (&["f11"], "F11", Some("F11")),
    (&["f12"], "F12", Some("F12")),
];

/// Whether it is held, its place and its meaning.
type Modifier = (fn(&Modifiers) -> bool, &'static str, &'static str);

/// GPUI doesn't tell the left one from the right.
const MODIFIERS: [Modifier; 4] = [
    (|held| held.shift, "ShiftLeft", "Shift"),
    (|held| held.control, "ControlLeft", "Control"),
    (|held| held.alt, "AltLeft", "Alt"),
    (|held| held.platform, "SuperLeft", "Super"),
];

/// Where a key is, and what it means. None for one the engine has no name for.
fn named(stroke: &Keystroke) -> Option<(String, String)> {
    let key = stroke.key.as_str();
    let typed = || stroke.key_char.clone().unwrap_or(key.into());
    if let [letter @ b'a'..=b'z'] = key.as_bytes() {
        return Some((
            format!("Key{}", letter.to_ascii_uppercase() as char),
            typed(),
        ));
    }
    let (_, code, meaning) = KEYS.iter().find(|(names, ..)| names.contains(&key))?;
    Some((code.to_string(), meaning.map_or_else(typed, Into::into)))
}

#[derive(Debug, PartialEq)]
enum Down {
    /// The engine heard it, with this meaning: it must hear the same when the key goes up.
    Heard(String),
    /// Still down after the engine was told that it is up. Its repeats are for nobody: a W held a moment longer than the
    /// flight must not choose a tool.
    Spent,
}

/// The keys that are down, by their places.
#[derive(Debug, Default)]
pub struct Keys(BTreeMap<String, Down>);

fn up(code: &str, key: &str) -> Input {
    Input::Key {
        code: code.into(),
        key: key.into(),
        pressed: false,
    }
}

impl Keys {
    fn down(&mut self, code: String, key: String) -> Option<Input> {
        if let Some(Down::Heard(_)) = self.0.get(&code) {
            return None;
        }
        self.0.insert(code.clone(), Down::Heard(key.clone()));
        Some(Input::Key {
            code,
            key,
            pressed: true,
        })
    }

    fn up(&mut self, code: &str) -> Option<Input> {
        match self.0.remove(code)? {
            Down::Heard(key) => Some(up(code, &key)),
            Down::Spent => None,
        }
    }

    /// A key that is the engine's went down, or repeats.
    pub fn press(&mut self, stroke: &Keystroke) -> Option<Input> {
        let (code, key) = named(stroke)?;
        self.down(code, key)
    }

    pub fn release(&mut self, stroke: &Keystroke) -> Option<Input> {
        self.up(&named(stroke)?.0)
    }

    pub fn is_spent(&self, stroke: &Keystroke) -> bool {
        named(stroke).is_some_and(|(code, _)| self.0.get(&code) == Some(&Down::Spent))
    }

    pub fn hold(&mut self, held: &Modifiers) -> Vec<Input> {
        (MODIFIERS.iter())
            .filter_map(|(is_held, code, key)| match is_held(held) {
                true => self.down((*code).into(), (*key).into()),
                false => self.up(code),
            })
            .collect()
    }

    /// These keys are no longer the engine's.
    fn spend(&mut self, which: impl Fn(&str) -> bool) -> Vec<Input> {
        (self.0.iter_mut())
            .filter(|(code, _)| which(code))
            .filter_map(|(code, down)| match std::mem::replace(down, Down::Spent) {
                Down::Heard(key) => Some(up(code, &key)),
                Down::Spent => None,
            })
            .collect()
    }

    /// The editor has the keys again. The engine still hears the modifiers.
    pub fn give_back(&mut self) -> Vec<Input> {
        self.spend(|code| MODIFIERS.iter().all(|(_, modifier, _)| *modifier != code))
    }

    /// The keyboard is another's, and so are the releases.
    pub fn let_go(&mut self) -> Vec<Input> {
        let inputs = self.spend(|_| true);
        self.0.clear();
        inputs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn stroke(key: &str, typed: Option<&str>) -> Keystroke {
        Keystroke {
            key: key.into(),
            key_char: typed.map(Into::into),
            modifiers: Modifiers::default(),
        }
    }

    /// Inputs as "+KeyW w" and "-KeyW w".
    fn said(inputs: impl IntoIterator<Item = Input>) -> Vec<String> {
        let one = |input| match input {
            Input::Key { code, key, pressed } => {
                format!("{}{code} {key}", if pressed { "+" } else { "-" })
            }
            other => panic!("{other:?} is no key"),
        };
        inputs.into_iter().map(one).collect()
    }

    #[test]
    fn keys_have_a_place_and_a_meaning() {
        let rows = [
            ("w", Some("w"), Some(("KeyW", "w"))),
            ("w", Some("W"), Some(("KeyW", "W"))),
            // With Control it types nothing.
            ("s", None, Some(("KeyS", "s"))),
            ("1", Some("1"), Some(("Digit1", "1"))),
            ("!", Some("!"), Some(("Digit1", "!"))),
            ("space", Some(" "), Some(("Space", "Space"))),
            ("left", None, Some(("ArrowLeft", "ArrowLeft"))),
            ("f12", None, Some(("F12", "F12"))),
            ("shift", None, None),
            ("ö", Some("ö"), None),
        ];
        for (key, typed, expected) in rows {
            let expected = expected.map(|(code, key)| (code.to_string(), key.to_string()));
            assert_eq!(named(&stroke(key, typed)), expected, "{key}");
        }
        let mut names = HashSet::new();
        for name in KEYS.iter().flat_map(|(names, ..)| *names) {
            assert!(names.insert(name), "{name} twice");
        }
    }

    #[test]
    fn the_engine_hears_every_key_once_down_and_once_up() {
        let mut keys = Keys::default();
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        let (w, d) = (stroke("w", Some("w")), stroke("d", Some("d")));
        assert_eq!(said(keys.press(&w)), ["+KeyW w"]);
        assert_eq!(said(keys.press(&w)), [""; 0], "a repeat");
        assert_eq!(said(keys.hold(&shift)), ["+ShiftLeft Shift"]);
        assert_eq!(said(keys.hold(&shift)), [""; 0], "no change");
        let large = stroke("w", Some("W"));
        assert_eq!(said(keys.release(&large)), ["-KeyW w"], "as it went down");
        assert_eq!(said(keys.press(&d)), ["+KeyD d"]);
        assert_eq!(said(keys.give_back()), ["-KeyD d"], "not the modifiers");
        assert!(keys.is_spent(&d) && !keys.is_spent(&w));
        assert_eq!(said(keys.press(&d)), ["+KeyD d"], "the engine's again");
        keys.give_back();
        assert_eq!(said(keys.release(&d)), [""; 0], "it was told before");
        assert!(!keys.is_spent(&d));
        keys.press(&w);
        assert_eq!(said(keys.let_go()), ["-KeyW w", "-ShiftLeft Shift"]);
        assert_eq!(said(keys.release(&w)), [""; 0]);
    }
}
