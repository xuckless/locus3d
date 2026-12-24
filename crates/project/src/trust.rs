//! Which projects may build and start things on this machine: those that were made here, and those that somebody allowed. The
//! list is a file of the person's own outside of every project, as one that could vouch for itself would.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

/// What a program says in place of what it does not do.
pub const REFUSED: &str = "this project was not made on this machine, so nothing of it is built or started: its scripts could run any program. \
Whoever owns the machine can allow it, in the editor or by `locus trust` in its directory";

/// The name of the list.
pub const FILE: &str = "trusted.json";

/// The list: directories, each with all below it.
pub struct Trusted {
    file: PathBuf,
}

impl Trusted {
    /// That of whoever runs this.
    pub fn own() -> Self {
        Self::within(env::var_os("XDG_DATA_HOME").as_deref(), env::home_dir())
    }

    fn within(data: Option<&OsStr>, home: Option<PathBuf>) -> Self {
        let data = data.map(PathBuf::from).filter(|data| data.is_absolute());
        let data = data.or_else(|| Some(home?.join(".local/share")));
        Self {
            file: data.unwrap_or_default().join("locus3d").join(FILE),
        }
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    /// One that can't be read allows nothing.
    fn read(&self) -> Vec<PathBuf> {
        let list = fs::read(&self.file).ok();
        let list = list.and_then(|list| serde_json::from_slice(&list).ok());
        list.unwrap_or_default()
    }

    fn write(&self, list: &[PathBuf]) -> io::Result<()> {
        let list = serde_json::to_vec_pretty(list)?;
        fs::create_dir_all(self.file.parent().expect("a file in a directory"))?;
        let beside = self.file.with_extension(std::process::id().to_string());
        fs::write(&beside, list)?;
        fs::rename(beside, &self.file)
    }

    /// The directory by which a project is allowed: its own, or one that it is in.
    pub fn by(&self, project: &Path) -> Option<PathBuf> {
        // By where it really is, as a link in an allowed directory may lead anywhere.
        let project = project.canonicalize().ok()?;
        self.read().into_iter().find(|by| project.starts_with(by))
    }

    pub fn has(&self, project: &Path) -> bool {
        self.by(project).is_some()
    }

    /// Answers with where it really is, which is what is allowed.
    pub fn allow(&self, project: &Path) -> io::Result<PathBuf> {
        let project = project.canonicalize()?;
        if !self.has(&project) {
            let mut list = self.read();
            list.push(project.clone());
            self.write(&list)?;
        }
        Ok(project)
    }

    /// Takes a directory off the list. Whether it was on it.
    pub fn forget(&self, project: &Path) -> io::Result<bool> {
        let project = project.canonicalize()?;
        let mut list = self.read();
        let before = list.len();
        list.retain(|by| *by != project);
        let was = list.len() < before;
        if was {
            self.write(&list)?;
        }
        Ok(was)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_allowed_is() {
        let dir = tempfile::tempdir().unwrap();
        let at = |path: &str| dir.path().join(path);
        for project in ["mine/one", "mine/two", "mineral", "theirs"] {
            fs::create_dir_all(at(project)).unwrap();
        }
        let list = Trusted::within(Some(at("data").as_os_str()), None);
        assert!(!list.has(&at("mine")));
        list.allow(&at("mine")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(at("theirs"), at("mine/link")).unwrap();
        for (project, expected) in [
            ("mine", true),
            ("mine/one", true),
            ("mine/../mine/two", true),
            // Not by its letters alone.
            ("mineral", false),
            ("mine/../theirs", false),
            ("mine/link", false),
            ("mine/nowhere", false),
        ] {
            assert_eq!(list.has(&at(project)), expected, "{project}");
        }
        assert!(!list.forget(&at("mine/one")).unwrap());
        assert_eq!(list.by(&at("mine/one")), at("mine").canonicalize().ok());
        assert!(list.forget(&at("mine")).unwrap());
        assert!(!list.has(&at("mine")));

        list.allow(&at("mine")).unwrap();
        fs::write(list.file(), "broken").unwrap();
        assert!(!list.has(&at("mine")));
    }

    #[test]
    fn the_list_is_the_persons_own() {
        for (data, home, expected) in [
            (Some("/data"), "/me", "/data/locus3d/trusted.json"),
            // From wherever it is started, a project could say what is in there.
            (Some("data"), "/me", "/me/.local/share/locus3d/trusted.json"),
            (None, "/me", "/me/.local/share/locus3d/trusted.json"),
        ] {
            let list = Trusted::within(data.map(OsStr::new), Some(home.into()));
            assert_eq!(list.file(), Path::new(expected));
        }
    }
}
