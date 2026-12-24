//! A text against its file: what is unsaved, and what happens when somebody else writes the file. Nothing is written over
//! or thrown away without the person knowing.

/// The file as it was last seen.
#[derive(Debug, PartialEq)]
enum Disk {
    /// It holds the base.
    AsKnown,
    Gone,
    /// Somebody wrote this, while the text had changes of its own.
    Other(String),
}

#[derive(Debug, PartialEq)]
pub struct Kept {
    /// What the file held when the text and it last agreed.
    base: String,
    disk: Disk,
}

impl Kept {
    /// The text as it was read from its file.
    pub fn new(base: String) -> Self {
        Self {
            base,
            disk: Disk::AsKnown,
        }
    }

    pub fn unsaved(&self, text: &str) -> bool {
        text != self.base || self.disk == Disk::Gone
    }

    /// Whether the person has to say which one counts, the text or the file.
    pub fn disputed(&self) -> bool {
        matches!(self.disk, Disk::Other(_))
    }

    /// Looks at what the file holds now (none: it is gone). Gives what `text` has to become, when it had no changes.
    pub fn see(&mut self, found: Option<String>, text: &str) -> Option<String> {
        self.disk = match found {
            None => Disk::Gone,
            Some(found) if found == self.base => Disk::AsKnown,
            Some(found) if found == text || text == self.base => {
                self.base.clone_from(&found);
                self.disk = Disk::AsKnown;
                return (found != text).then_some(found);
            }
            Some(found) => Disk::Other(found),
        };
        None
    }

    /// The text was written to the file.
    pub fn saved(&mut self, text: String) {
        *self = Self::new(text);
    }

    /// The person knows what somebody wrote, so the next save may write over it. Gives that, for who wants it instead.
    pub fn settle(&mut self) -> Option<String> {
        let Disk::Other(theirs) = &self.disk else {
            return None;
        };
        *self = Self::new(theirs.clone());
        Some(self.base.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_look_at_the_file_does() {
        // The text was read as "a". What it is now, what the file holds, what the text becomes, and then: unsaved,
        // disputed.
        let rows = [
            ("a", Some("a"), None, false, false),
            ("b", Some("a"), None, true, false),
            ("a", Some("c"), Some("c"), false, false),
            ("b", Some("b"), None, false, false),
            ("b", Some("c"), None, true, true),
            ("a", None, None, true, false),
            ("b", None, None, true, false),
        ];
        for (text, found, becomes, unsaved, disputed) in rows {
            let mut kept = Kept::new("a".into());
            let new = kept.see(found.map(str::to_string), text);
            assert_eq!(new.as_deref(), becomes, "{text} {found:?}");
            let text = new.as_deref().unwrap_or(text);
            assert_eq!(kept.unsaved(text), unsaved, "{text} {found:?}");
            assert_eq!(kept.disputed(), disputed, "{text} {found:?}");
        }
    }

    #[test]
    fn a_dispute_ends_by_an_answer_or_by_itself() {
        let disputed = || {
            let mut kept = Kept::new("a".into());
            assert_eq!(kept.see(Some("c".into()), "b"), None);
            kept
        };
        let mut mine = disputed();
        assert_eq!(mine.settle().as_deref(), Some("c"));
        assert_eq!(mine.see(Some("c".into()), "b"), None);
        assert!(mine.unsaved("b") && !mine.disputed(), "it may be saved now");
        assert!(!mine.unsaved("c"), "or theirs is taken");
        assert_eq!(mine.settle(), None);
        let mut back = disputed();
        back.see(Some("a".into()), "b");
        assert!(back.unsaved("b") && !back.disputed(), "they took it back");
        // A file that somebody replaces is gone for a moment.
        let mut replaced = Kept::new("a".into());
        replaced.see(None, "a");
        assert_eq!(replaced.see(Some("c".into()), "a").as_deref(), Some("c"));
    }
}
