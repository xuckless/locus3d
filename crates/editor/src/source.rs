//! Places in the text of a script or another file, and the person's own editor to show them in.

use std::{
    env,
    ffi::OsString,
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

use locus_protocol::{Level, Log, ScriptError};

use crate::files::Kind;

/// Lines and columns count from 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spot {
    /// From the project's directory.
    pub file: PathBuf,
    pub line: Option<u32>,
    pub column: Option<u32>,
}

/// How an editor is told the place.
#[derive(Clone, Copy)]
enum Tells {
    /// `file:line:column`, after these words.
    Joined(&'static [&'static str]),
    /// `--line line --column column file`
    Named,
}

/// The editors with a window of their own, by command. One in a terminal has none to open in.
const EDITORS: [(&str, Tells); 14] = [
    ("zed", Tells::Joined(&[])),
    ("zeditor", Tells::Joined(&[])),
    ("code", Tells::Joined(&["--goto"])),
    ("codium", Tells::Joined(&["--goto"])),
    ("cursor", Tells::Joined(&["--goto"])),
    ("windsurf", Tells::Joined(&["--goto"])),
    ("subl", Tells::Joined(&[])),
    ("webstorm", Tells::Named),
    ("rustrover", Tells::Named),
    ("idea", Tells::Named),
    ("clion", Tells::Named),
    ("pycharm", Tells::Named),
    ("fleet", Tells::Joined(&[])),
    ("kate", Tells::Named),
];

impl Spot {
    pub fn of_file(file: &Path) -> Self {
        Self {
            file: file.into(),
            ..Self::default()
        }
    }

    pub fn of_error(file: &str, error: &ScriptError) -> Self {
        Self {
            file: file.into(),
            line: error.line,
            column: error.column,
        }
    }

    /// Where a script said something, or what is wrong in a file. An error begins with its place, as compilers write it: "scripts/a.ts:3:7: …".
    pub fn of_log(log: &Log) -> Option<Self> {
        let file = PathBuf::from(&log.from);
        if !matches!(
            Kind::of(&file),
            Kind::Script | Kind::Material | Kind::Pose | Kind::Text
        ) {
            return None;
        }
        // That of a file which a script imports names it, and not the script.
        let named = (log.text.split_once(':')).map(|(word, _)| PathBuf::from(word));
        let named =
            named.filter(|named| log.level == Level::Error && Kind::of(named) == Kind::Script);
        let file = named.unwrap_or(file);
        let place = (file.to_str())
            .and_then(|from| log.text.strip_prefix(from)?.strip_prefix(':'))
            .unwrap_or_default();
        let mut numbers = place.split(':').map_while(|word| word.parse().ok());
        Some(Self {
            file,
            line: numbers.next(),
            column: numbers.next(),
        })
    }

    fn arguments(&self, project: &Path, tells: Tells) -> Vec<OsString> {
        let mut file = project.join(&self.file).into_os_string();
        let numbers = [("--line", self.line), ("--column", self.column)];
        let numbers = (numbers.into_iter()).map_while(|(name, number)| Some((name, number?)));
        match tells {
            Tells::Joined(words) => {
                numbers.for_each(|(_, number)| file.push(format!(":{number}")));
                words.iter().map(OsString::from).chain([file]).collect()
            }
            Tells::Named => numbers
                .flat_map(|(name, number)| [name.into(), number.to_string().into()])
                .chain([file])
                .collect(),
        }
    }
}

/// Opens a text at a place: in the editor that VISUAL or EDITOR names, else in the first known one that is installed, else
/// in the desktop's own for plain text, which is not told the line. Not by the file's type: to the desktop a ".ts" is a
/// video.
pub fn open(project: &Path, place: &Spot) -> io::Result<()> {
    let known = |command: &Path| {
        let name = command.file_name()?;
        EDITORS.iter().find(|(editor, _)| name == *editor)
    };
    let chosen = (["VISUAL", "EDITOR"].into_iter())
        .filter_map(|name| Some(PathBuf::from(env::var_os(name)?)))
        .find_map(|command| known(&command).map(|(_, tells)| (command, *tells)));
    let installed = || {
        let path = env::var_os("PATH")?;
        (EDITORS.iter())
            .find(|(editor, _)| env::split_paths(&path).any(|folder| folder.join(editor).is_file()))
            .map(|(editor, tells)| (PathBuf::from(editor), *tells))
    };
    let mut command = match chosen.or_else(installed) {
        Some((editor, tells)) => {
            let mut command = Command::new(editor);
            command.args(place.arguments(project, tells));
            command
        }
        None => {
            let asked = Command::new("xdg-mime")
                .args(["query", "default", "text/plain"])
                .output()?;
            let mut command = Command::new("gtk-launch");
            command.arg(String::from_utf8_lossy(&asked.stdout).trim());
            command.arg(project.join(&place.file));
            command
        }
    };
    let mut editor = (command.current_dir(project).stdin(Stdio::null())).spawn()?;
    // Some stay until their window closes. Someone has to hear of their end.
    thread::spawn(move || editor.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_the_log_names_its_place() {
        let rows = [
            (
                "scripts/a.ts",
                "scripts/a.ts:3:7: no such name: x",
                Some((Some(3), Some(7))),
            ),
            (
                "scripts/a.ts",
                "scripts/a.ts:3: 4: x",
                Some((Some(3), None)),
            ),
            (
                "scripts/a.ts",
                "scripts/a.ts: can't be read",
                Some((None, None)),
            ),
            ("scripts/a.ts", "score: 3", Some((None, None))),
            (
                "animations/a.json",
                "animations/a.json:3:7: x",
                Some((Some(3), Some(7))),
            ),
            ("locus_engine::view", "a:3:7: x", None),
        ];
        for (from, text, expected) in rows {
            let log = Log {
                level: Level::Info,
                from: from.into(),
                text: text.into(),
            };
            let expected = expected.map(|(line, column)| Spot {
                file: from.into(),
                line,
                column,
            });
            assert_eq!(Spot::of_log(&log), expected, "{text}");
        }
    }

    #[test]
    fn an_editor_is_told_the_place() {
        let joined = Tells::Joined(&["--goto"]);
        let rows: [(_, _, _, &[&str]); 5] = [
            (joined, Some(3), Some(7), &["--goto", "/p/a.ts:3:7"]),
            (joined, Some(3), None, &["--goto", "/p/a.ts:3"]),
            (joined, None, None, &["--goto", "/p/a.ts"]),
            (
                Tells::Named,
                Some(3),
                Some(7),
                &["--line", "3", "--column", "7", "/p/a.ts"],
            ),
            (Tells::Named, None, None, &["/p/a.ts"]),
        ];
        for (tells, line, column, expected) in rows {
            let place = Spot {
                file: "a.ts".into(),
                line,
                column,
            };
            assert_eq!(place.arguments(Path::new("/p"), tells), expected);
        }
    }
}
