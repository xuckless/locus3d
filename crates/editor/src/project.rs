//! Projects: directories the engine is started in, and which were open lately. New ones come from `locus_project`.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

/// What a project keeps its files in. Neither has to be there.
pub const ASSETS: &str = "assets";
const SCENES: &str = "scenes";

/// As many as the start screen shows.
const MOST: usize = 12;

/// The project a scene file belongs to: the one whose `scenes` it is in, else the file's own directory.
pub fn of_scene(scene: &Path) -> &Path {
    let scenes = scene.ancestors().skip(1).find(|at| at.ends_with(SCENES));
    (scenes.or(Some(scene)).and_then(Path::parent)).unwrap_or(scene)
}

/// Where a scene without a file is to be saved.
pub fn scenes(project: &Path) -> PathBuf {
    let scenes = project.join(SCENES);
    match scenes.is_dir() {
        true => scenes,
        false => project.into(),
    }
}

pub fn name(project: &Path) -> String {
    let name = project.file_name().unwrap_or(project.as_os_str());
    name.to_string_lossy().into_owned()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub project: PathBuf,
    /// The scene that was open last.
    pub scene: Option<PathBuf>,
}

/// The projects that were open lately, the last one first, in a file of the user's.
pub struct Recent {
    file: PathBuf,
    pub entries: Vec<Entry>,
}

impl Recent {
    /// From the user's state directory. A list that can't be read is an empty one.
    pub fn load() -> Self {
        let state = (env::var_os("XDG_STATE_HOME").map(PathBuf::from))
            .filter(|path| path.is_absolute())
            .or_else(|| Some(env::home_dir()?.join(".local/state")))
            .unwrap_or_default();
        Self::read(state.join("locus3d/projects.json"))
    }

    fn read(file: PathBuf) -> Self {
        let list = fs::read(&file).ok();
        let list: Vec<Value> =
            (list.and_then(|bytes| serde_json::from_slice(&bytes).ok())).unwrap_or_default();
        let path = |value: &Value| value.as_str().map(PathBuf::from);
        let entry = |value: &Value| {
            Some(Entry {
                project: path(&value["project"])?,
                scene: path(&value["scene"]),
            })
        };
        Self {
            file,
            entries: list.iter().filter_map(entry).collect(),
        }
    }

    /// The scene to open a project with: the last one, else the first of its `scenes`.
    pub fn scene(&self, project: &Path) -> Option<PathBuf> {
        let last = self.entries.iter().find(|entry| entry.project == project);
        let last = last.and_then(|entry| entry.scene.clone());
        last.filter(|scene| scene.is_file()).or_else(|| {
            let files = fs::read_dir(project.join(SCENES)).ok()?;
            (files.flatten().map(|file| file.path()))
                .filter(|path| path.extension().is_some_and(|extension| extension == "bsn"))
                .min()
        })
    }

    /// Puts a project first, with the scene it has open.
    pub fn saw(&mut self, project: &Path, scene: Option<&Path>) -> io::Result<()> {
        let entry = Entry {
            project: project.into(),
            scene: scene.map(Path::to_path_buf),
        };
        if self.entries.first() == Some(&entry) {
            return Ok(());
        }
        self.entries.retain(|entry| entry.project != project);
        self.entries.insert(0, entry);
        self.entries.truncate(MOST);
        self.save()
    }

    /// Takes a project off the list. Its files stay.
    pub fn forget(&mut self, project: &Path) -> io::Result<()> {
        self.entries.retain(|entry| entry.project != project);
        self.save()
    }

    fn save(&self) -> io::Result<()> {
        let rows = (self.entries.iter())
            .map(|entry| json!({"project": entry.project, "scene": entry.scene}));
        fs::create_dir_all(self.file.parent().expect("it is a file in a directory"))?;
        // In one step, so that a list half written is never read.
        let new = self.file.with_extension("new");
        fs::write(&new, Value::from_iter(rows).to_string())?;
        fs::rename(new, &self.file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_names_its_project() {
        let rows = [
            ("/games/run/scenes/main.bsn", "/games/run"),
            ("/games/run/scenes/city/north.bsn", "/games/run"),
            ("/games/run/main.bsn", "/games/run"),
            ("/main.bsn", "/"),
        ];
        for (scene, project) in rows {
            assert_eq!(of_scene(Path::new(scene)), Path::new(project), "{scene}");
        }
    }

    #[test]
    fn projects_are_remembered_with_their_scenes() {
        let at = tempfile::tempdir().unwrap();
        let (one, two) = (at.path().join("one"), at.path().join("two"));
        let main = one.join("scenes/main.bsn");
        fs::create_dir_all(one.join(SCENES)).unwrap();
        fs::write(&main, "").unwrap();

        let file = at.path().join("state/projects.json");
        let mut recent = Recent::read(file.clone());
        assert_eq!(recent.scene(&one), Some(main.clone()));
        let other = one.join("other.bsn");
        fs::write(&other, "").unwrap();
        recent.saw(&two, None).unwrap();
        recent.saw(&one, Some(&other)).unwrap();

        let mut again = Recent::read(file);
        assert_eq!(again.entries, recent.entries);
        assert_eq!(again.entries[0].project, one);
        assert_eq!(again.scene(&one), Some(other.clone()));
        fs::remove_file(other).unwrap();
        assert_eq!(again.scene(&one), Some(main), "the last one is gone");
        again.forget(&one).unwrap();
        assert_eq!(again.entries.len(), 1);
    }
}
