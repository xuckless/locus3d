//! The project's files as the asset browser sees them: their kinds, a scan of the disk, and changes to them.

use std::{
    fs, io,
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Folder,
    Scene,
    Model,
    Script,
    Image,
    Sound,
    Text,
    Other,
}

/// Each kind's icon and file extensions. A new kind of file is a new row.
const KINDS: [(Kind, &str, &[&str]); 8] = [
    (Kind::Folder, "folder", &[]),
    (Kind::Scene, "clapperboard", &["bsn"]),
    (Kind::Model, "package", &["glb", "gltf"]),
    (Kind::Script, "file-code", &["ts", "js", "rs"]),
    (Kind::Image, "image", &["png", "jpg", "jpeg", "webp"]),
    (Kind::Sound, "music", &["ogg", "wav", "mp3", "flac"]),
    (
        Kind::Text,
        "file-text",
        &["md", "txt", "json", "jsonl", "toml"],
    ),
    (Kind::Other, "file", &[]),
];

/// What a scan leaves out, beside hidden files: made by tools, and large.
const LEFT_OUT: [&str; 2] = ["target", "node_modules"];
/// A scan stops here. More is no project, but someone's home directory.
const MOST: usize = 20_000;

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    /// From the project's directory.
    pub path: PathBuf,
    pub kind: Kind,
    pub changed: Option<SystemTime>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    /// Folders first, then by name.
    pub files: Vec<File>,
    /// There are more than `MOST`.
    pub cut: bool,
}

impl Kind {
    pub fn of(path: &Path) -> Self {
        let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase());
        let is = |extensions: &[&str]| {
            extension
                .as_deref()
                .is_some_and(|e| extensions.contains(&e))
        };
        (KINDS.iter().find(|(_, _, extensions)| is(extensions))).map_or(Self::Other, |row| row.0)
    }

    pub fn icon(self) -> &'static str {
        let row = KINDS.iter().find(|(kind, ..)| *kind == self);
        row.expect("every kind has a row, which a test checks").1
    }
}

impl File {
    pub fn name(&self) -> String {
        let name = self.path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }
}

/// All files under a directory. Those that can't be read are not there. Links to directories are not followed, as they
/// may lead back.
pub fn scan(project: &Path) -> Listing {
    let mut listing = Listing::default();
    let mut folders = vec![PathBuf::new()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(project.join(&folder))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name();
            let word = name.to_string_lossy();
            let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if word.starts_with('.') || is_folder && LEFT_OUT.contains(&&*word) {
                continue;
            }
            if listing.files.len() == MOST {
                listing.cut = true;
                folders.clear();
                break;
            }
            let path = folder.join(&name);
            if is_folder {
                folders.push(path.clone());
            }
            listing.files.push(File {
                kind: if is_folder {
                    Kind::Folder
                } else {
                    Kind::of(&path)
                },
                changed: (entry.metadata().and_then(|data| data.modified())).ok(),
                path,
            });
        }
    }
    let order = |file: &File| (file.kind != Kind::Folder, file.name().to_lowercase());
    listing
        .files
        .sort_by_cached_key(|file| (order(file), file.path.clone()));
    listing
}

impl Listing {
    /// A folder's files, or with `words` all below it whose name has them.
    pub fn shown(&self, folder: &Path, words: &str) -> Vec<&File> {
        let words = words.trim().to_lowercase();
        let fits = |file: &&File| match words.is_empty() {
            true => file.path.parent() == Some(folder),
            false => file.path.starts_with(folder) && file.name().to_lowercase().contains(&words),
        };
        self.files.iter().filter(fits).collect()
    }
}

/// Gives a file or folder another name in its folder. Nothing is written over.
pub fn rename(from: &Path, name: &str) -> io::Result<PathBuf> {
    let to = from.with_file_name(plain(name)?);
    if to != from {
        free(&to)?;
        fs::rename(from, &to)?;
    }
    Ok(to)
}

/// Makes "New Folder", or "New Folder 2" where there is one.
pub fn new_folder(within: &Path) -> io::Result<PathBuf> {
    let names = (1..).map(|count| match count {
        1 => "New Folder".into(),
        count => format!("New Folder {count}"),
    });
    for path in names.map(|name| within.join(name)) {
        match fs::create_dir(&path) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            made => return made.map(|()| path),
        }
    }
    unreachable!("the names don't end")
}

/// A name that stays in its folder and does not hide.
fn plain(name: &str) -> io::Result<&str> {
    let mut parts = Path::new(name).components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(only)), None) if only == name && !name.starts_with('.') => Ok(name),
        _ => Err(io::Error::other(format!("{name:?} can't be a file's name"))),
    }
}

fn free(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(io::Error::other(format!(
            "{} is there already",
            path.display()
        ))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_have_rows_and_icons() {
        for (kind, icon, extensions) in KINDS {
            assert_eq!(kind.icon(), icon, "{kind:?} twice");
            assert!(parallax::icons::lookup(icon).is_some(), "no icon {icon}");
            for extension in extensions {
                assert_eq!(Kind::of(Path::new(&format!("a.{extension}"))), kind);
            }
        }
        assert_eq!(Kind::of(Path::new("TREE.GLB")), Kind::Model);
        assert_eq!(Kind::of(Path::new("LICENSE")), Kind::Other);
    }

    #[test]
    fn a_scan_a_search_and_changes() {
        let at = tempfile::tempdir().unwrap();
        let project = at.path();
        for folder in ["assets/models", "target/debug", ".git"] {
            fs::create_dir_all(project.join(folder)).unwrap();
        }
        for file in [
            "assets/models/Tree.glb",
            "assets/a.png",
            "z.md",
            ".git/x",
            "target/y",
        ] {
            fs::write(project.join(file), file).unwrap();
        }
        let names = |folder: &str, words: &str| -> Vec<String> {
            let listing = scan(project);
            let shown = listing.shown(Path::new(folder), words);
            shown.into_iter().map(File::name).collect()
        };
        assert_eq!(names("", ""), ["assets", "z.md"]);
        assert_eq!(names("assets", ""), ["models", "a.png"]);
        assert_eq!(names("", "tree"), ["Tree.glb"]);
        assert_eq!(names("assets/models", "png"), [""; 0]);

        let (image, note) = (project.join("assets/a.png"), project.join("z.md"));
        for bad in ["", ".", "..", "a/b", "/a", "a/", ".hidden"] {
            assert!(rename(&image, bad).is_err(), "{bad:?}");
        }
        assert!(rename(&image, "models").is_err(), "it is taken");
        assert_eq!(fs::read_to_string(&image).unwrap(), "assets/a.png");
        assert_eq!(rename(&note, "z.md").unwrap(), note, "the same name");
        rename(&image, "b.png").unwrap();
        assert_eq!(names("assets", ""), ["models", "b.png"]);
        assert_eq!(new_folder(project).unwrap(), project.join("New Folder"));
        assert_eq!(new_folder(project).unwrap(), project.join("New Folder 2"));
    }
}
