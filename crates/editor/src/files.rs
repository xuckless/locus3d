//! The project's files as the asset browser sees them: their kinds, a scan of the disk, and changes to them.

use std::{
    fs, io,
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

use crate::look::Tone;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Folder,
    Scene,
    Model,
    Material,
    Pose,
    Script,
    Image,
    Sound,
    Text,
    Other,
}

/// What the engine calls a material by.
const MATERIAL: &str = "material.json";
const POSE: &str = "pose.json";

type Row = (Kind, &'static str, Tone, &'static [&'static str]);

/// Each kind's icon, colour and file extensions. A new kind of file is a new row. The first that fits counts.
const KINDS: [Row; 10] = [
    (Kind::Folder, "folder", Tone::Quiet, &[]),
    (Kind::Scene, "clapperboard", Tone::Scene, &["bsn"]),
    (Kind::Model, "package", Tone::Model, &["glb", "gltf"]),
    (Kind::Material, "palette", Tone::Mesh, &[MATERIAL]),
    (Kind::Pose, "bone", Tone::Model, &[POSE]),
    (Kind::Script, "file-code", Tone::Script, &["ts", "js", "rs"]),
    (
        Kind::Image,
        "image",
        Tone::Picture,
        &["png", "jpg", "jpeg", "webp", "hdr", "exr"],
    ),
    (
        Kind::Sound,
        "music",
        Tone::Sound,
        &["ogg", "wav", "mp3", "flac"],
    ),
    (
        Kind::Text,
        "file-text",
        Tone::Quiet,
        &["md", "txt", "json", "jsonl", "toml"],
    ),
    (Kind::Other, "file", Tone::Quiet, &[]),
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
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let name = name.to_lowercase();
        let is = |extensions: &[&str]| {
            let mut rests = extensions.iter().filter_map(|e| name.strip_suffix(e));
            rests.any(|rest| rest.ends_with('.'))
        };
        (KINDS.iter().find(|(.., extensions)| is(extensions))).map_or(Self::Other, |row| row.0)
    }

    pub fn icon(self) -> (&'static str, Tone) {
        let row = KINDS.iter().find(|(kind, ..)| *kind == self);
        let (_, image, tone, _) = row.expect("every kind has a row, which a test checks");
        (image, *tone)
    }
}

impl File {
    pub fn new(path: PathBuf) -> Self {
        Self {
            kind: Kind::of(&path),
            changed: None,
            path,
        }
    }

    pub fn name(&self) -> String {
        let name = self.path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }

    /// What of its name a person changes, and the rest, without which it would be no material any more.
    pub fn title(&self) -> (String, String) {
        let name = self.name();
        let at = match self.kind {
            Kind::Material => name.len() - MATERIAL.len() - 1,
            Kind::Pose => name.len() - POSE.len() - 1,
            _ => name.len(),
        };
        let (title, end) = name.split_at(at);
        (title.into(), end.into())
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

/// Writes a file in one step: beside it first, so that nobody reads half of one, and a crash or a full disk leaves the old
/// one whole.
pub fn write_whole(path: &Path, text: &str) -> io::Result<()> {
    // Through a link, or the link itself would become the file.
    let path = &fs::canonicalize(path).unwrap_or(path.into());
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    // Hidden, so the asset browser does not show it.
    let beside = path.with_file_name(format!(".{name}.new"));
    fs::write(&beside, text)?;
    if let Ok(old) = fs::metadata(path) {
        fs::set_permissions(&beside, old.permissions())?;
    }
    fs::rename(beside, path)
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

/// "New Folder", "New Folder 2" and so on.
fn names(name: &str) -> impl Iterator<Item = String> {
    (1..).map(move |count| match count {
        1 => name.into(),
        count => format!("{name} {count}"),
    })
}

/// Where a new material would be.
pub fn new_material(within: &Path) -> PathBuf {
    let mut paths = names("New Material").map(|name| within.join(format!("{name}.{MATERIAL}")));
    let free = paths.find(|path| !path.exists());
    free.expect("the names don't end")
}

/// What a new model of these words would be called in a folder.
pub fn new_model(within: &Path, words: &str) -> String {
    // Enough to tell it by.
    let mut name = words.to_lowercase();
    name.retain(|letter| letter.is_alphanumeric() || letter.is_whitespace());
    let words: Vec<&str> = name.split_whitespace().take(4).collect();
    let name = match words.is_empty() {
        true => "model".into(),
        false => words.join(" "),
    };
    let mut names = names(&name).map(|name| format!("{name}.glb"));
    let free = names.find(|name| !within.join(name).exists());
    free.expect("the names don't end")
}

/// Makes a folder of a name that is free.
pub fn new_folder(within: &Path) -> io::Result<PathBuf> {
    for path in names("New Folder").map(|name| within.join(name)) {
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
        for (kind, icon, tone, extensions) in KINDS {
            assert_eq!(kind.icon(), (icon, tone), "{kind:?} twice");
            assert!(parallax::icons::lookup(icon).is_some(), "no icon {icon}");
            for extension in extensions {
                assert_eq!(Kind::of(Path::new(&format!("a.{extension}"))), kind);
            }
        }
        assert_eq!(Kind::of(Path::new("TREE.GLB")), Kind::Model);
        for other in ["LICENSE", "png"] {
            assert_eq!(Kind::of(Path::new(other)), Kind::Other, "{other}");
        }
        for (file, title) in [
            ("a/Brick.material.json", ("Brick", ".material.json")),
            ("a/tree.glb", ("tree.glb", "")),
        ] {
            assert_eq!(
                File::new(file.into()).title(),
                (title.0.into(), title.1.into())
            );
        }
    }

    #[test]
    fn a_new_model_is_called_by_its_words() {
        let at = tempfile::tempdir().unwrap();
        fs::write(at.path().join("a crate.glb"), "").unwrap();
        for (words, name) in [
            (
                "An old, wooden CRATE with corners",
                "an old wooden crate.glb",
            ),
            ("a crate", "a crate 2.glb"),
            ("../..", "model.glb"),
        ] {
            assert_eq!(new_model(at.path(), words), name);
        }
    }

    #[test]
    fn a_written_file_stays_the_file_it_was() {
        let at = tempfile::tempdir().unwrap();
        let (path, link) = (at.path().join("a.sh"), at.path().join("link"));
        write_whole(&path, "old").unwrap();
        let mut rights = fs::metadata(&path).unwrap().permissions();
        #[cfg(unix)]
        {
            use std::os::unix::fs::{PermissionsExt, symlink};
            rights.set_mode(0o750);
            symlink(&path, &link).unwrap();
        }
        #[cfg(not(unix))]
        fs::hard_link(&path, &link).unwrap();
        fs::set_permissions(&path, rights).unwrap();
        let rights = fs::metadata(&path).unwrap().permissions();
        write_whole(&link, "new").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        assert_eq!(fs::metadata(&path).unwrap().permissions(), rights);
        assert_eq!(
            fs::read_dir(at.path()).unwrap().count(),
            2,
            "nothing is left"
        );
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
