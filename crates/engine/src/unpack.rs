//! The files of a project out of an APK into a directory. The engine, the cooker and the script hosts read, and some write,
//! files by `std::fs`; an APK's assets are no files. Unpacked once, they are, and nothing else has to know of APKs. It takes
//! the room twice.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

/// Among the assets, and kept beside the project: the scene to start with, then a line for each file with its hash and its
/// path, as `sha256sum` writes them.
pub const LIST: &str = "files";

/// Of each file its hash, by its path.
fn hashes(list: &str) -> BTreeMap<&str, &str> {
    (list.lines().skip(1))
        .filter_map(|line| line.split_once("  "))
        .map(|(hash, path)| (path, hash))
        .collect()
}

/// Brings `project` to what the APK holds, and gives the scene to start with. Files that the game or the player made stay.
pub fn unpack<R: Read>(project: &Path, open: impl Fn(&str) -> io::Result<R>) -> io::Result<String> {
    let mut list = String::new();
    open(LIST)?.read_to_string(&mut list)?;
    let kept = project.with_extension(LIST);
    let before = fs::read_to_string(&kept).unwrap_or_default();
    if before != list {
        let (old, new) = (hashes(&before), hashes(&list));
        // Ended halfway, the next start begins from nothing.
        if !before.is_empty() {
            fs::remove_file(&kept)?;
        }
        for path in old.keys().filter(|path| !new.contains_key(*path)) {
            // Someone may have done so already.
            let _ = fs::remove_file(project.join(path));
        }
        for (path, hash) in &new {
            let place = project.join(path);
            if old.get(path) == Some(hash) && place.exists() {
                continue;
            }
            fs::create_dir_all(place.parent().expect("it is below the project"))?;
            io::copy(
                &mut open(&format!("project/{path}"))?,
                &mut File::create(place)?,
            )?;
        }
        fs::write(kept, &list)?;
    }
    Ok(list.lines().next().unwrap_or_default().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_apk_changes_what_it_brought_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project");
        let opened = std::cell::RefCell::new(Vec::new());
        let unpack = |files: &[(&str, &'static str)]| {
            opened.take();
            super::unpack(&project, |name| {
                opened.borrow_mut().push(name.to_owned());
                files
                    .iter()
                    .find(|(file, _)| *file == name)
                    .map(|(_, text)| text.as_bytes())
                    .ok_or_else(|| io::ErrorKind::NotFound.into())
            })
        };
        let read = |file| fs::read_to_string(project.join(file)).ok();
        let first = [
            (
                LIST,
                "a.bsn\n1  a.bsn\n1  assets/gone.png\n1  .locus/my rock.glb\n",
            ),
            ("project/a.bsn", "scene"),
            ("project/assets/gone.png", "picture"),
            ("project/.locus/my rock.glb", "rock"),
        ];
        assert_eq!(unpack(&first).unwrap(), "a.bsn");
        assert_eq!(read(".locus/my rock.glb").as_deref(), Some("rock"));
        fs::write(project.join("input.user.json"), "{}").unwrap();
        assert_eq!(unpack(&first).unwrap(), "a.bsn");
        assert_eq!(*opened.borrow(), [LIST], "all is there already");

        let second = [
            (LIST, "b.bsn\n2  a.bsn\n1  .locus/my rock.glb\n1  b.bsn\n"),
            ("project/a.bsn", "other"),
        ];
        assert!(unpack(&second).is_err(), "b.bsn is missing");
        let whole = [second[0], second[1], ("project/b.bsn", "new"), first[3]];
        assert_eq!(unpack(&whole).unwrap(), "b.bsn");
        assert_eq!(read("a.bsn").as_deref(), Some("other"));
        assert_eq!(read("b.bsn").as_deref(), Some("new"));
        assert_eq!(read("assets/gone.png"), None);
        assert_eq!(read("input.user.json").as_deref(), Some("{}"));
    }
}
