//! Files of the project that a component names and that say as JSON what it does: read when they come into use and when they
//! change, refused with the place of what is wrong. One that breaks later stays as it was.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use bevy::prelude::*;
use locus_protocol::{Components, DataFile as Listed, Id, Level, ScriptError};

use crate::edit::{self, Record};
use crate::graph::{placed, told};
use crate::ids::SceneId;
use crate::instance::{Stamp, stamp};
use crate::script::{Project, inside};
use crate::server;

pub trait DataFile: Default + Send + Sync + 'static {
    /// The component that names it.
    type User: Component;
    fn name(user: &Self::User) -> &str;
    /// Reads and checks its text.
    fn parse(text: &str) -> Result<Self, ScriptError>;
    /// What a component may give something of its own for, by its field, as `behaviours` tells it.
    fn names(&self) -> BTreeMap<String, Components>;
    /// Whether an entity that names it has what it needs.
    fn suits(world: &World, project: &Path, id: Id, record: &Record) -> Result<(), String>;
}

/// The files in use, by their paths, each in the last version that made sense.
#[derive(Resource)]
pub struct Files<T>(BTreeMap<String, (Stamp, Arc<T>)>);

impl<T> Default for Files<T> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

/// Whether a component may name this file, or none yet.
pub fn is_path(file: &str, ending: &str) -> bool {
    // None yet: someone is about to choose it.
    file.is_empty() || inside(Path::new(file)) && file.ends_with(ending)
}

pub fn read<T: DataFile>(project: &Path, file: &str) -> Result<Arc<T>, String> {
    let text =
        fs::read_to_string(project.join(file)).map_err(|error| format!("{file}: {error}"))?;
    match T::parse(&text) {
        Ok(content) => Ok(Arc::new(content)),
        Err(error) => Err(told(file, &error)),
    }
}

/// The files in use, each with what is wrong with it now.
pub fn list<T: DataFile>(world: &mut World) -> Vec<Listed> {
    let mut found = world.query::<(&SceneId, &T::User)>();
    let mut users: BTreeMap<String, Vec<Id>> = BTreeMap::new();
    for (id, user) in found
        .iter(world)
        .filter(|(_, user)| !T::name(user).is_empty())
    {
        users.entry(T::name(user).into()).or_default().push(id.0);
    }
    let project = &world.resource::<Project>().0;
    let wrong = |file: &str, entities: &[Id]| {
        let text = match fs::read_to_string(project.join(file)) {
            Ok(text) => text,
            Err(error) => return Some(placed("", error.to_string())),
        };
        T::parse(&text).err().or_else(|| {
            let records = (entities.iter()).filter_map(|id| Some((*id, edit::read(world, *id)?)));
            let mut checked = records
                .map(|(id, record)| T::suits(world, project, id, &record))
                .filter_map(Result::err);
            Some(placed(&text, checked.next()?))
        })
    };
    (users.into_iter())
        .map(|(file, mut entities)| {
            entities.sort_unstable();
            Listed {
                names: get::<T>(world, &file).map_or_else(|_| default(), |content| content.names()),
                error: wrong(&file, &entities),
                file,
                entities,
            }
        })
        .collect()
}

/// What a file holds: the one in use, or as it is on the disk.
pub fn get<T: DataFile>(world: &World, file: &str) -> Result<Arc<T>, String> {
    match world.resource::<Files<T>>().0.get(file) {
        Some((_, content)) => Ok(content.clone()),
        None => read(&world.resource::<Project>().0, file),
    }
}

/// Reads the files anew that changed, and those that came into use.
pub fn refresh<T: DataFile>(world: &mut World) {
    let mut users = world.query::<&T::User>();
    let used: BTreeSet<String> = (users.iter(world).map(|user| T::name(user).to_owned()))
        .filter(|file| !file.is_empty())
        .collect();
    let project = world.resource::<Project>().0.clone();
    let mut files = world.resource_mut::<Files<T>>();
    files.0.retain(|file, _| used.contains(file));
    let mut said = Vec::new();
    for file in used {
        let now = stamp(&project, &file);
        let old = files.0.get_mut(&file);
        if old.as_ref().is_some_and(|(stamp, _)| *stamp == now) {
            continue;
        }
        match (read(&project, &file), old) {
            (Ok(content), _) => drop(files.0.insert(file, (now, content))),
            (Err(trouble), Some((stamp, _))) => {
                *stamp = now;
                said.push((file, format!("{trouble}. It stays as it was")));
            }
            // Refused when it was put there; gone or broken since.
            (Err(trouble), None) => {
                files.0.insert(file.clone(), (now, Arc::default()));
                said.push((file, format!("{trouble}. It does nothing")));
            }
        }
    }
    for (file, trouble) in said {
        server::say(world, Level::Error, &file, trouble);
    }
}
