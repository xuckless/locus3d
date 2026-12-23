//! Scenes in scenes: an entity with an `Instance` stands for a scene file, whose entities appear below it.
//!
//! They are entities like any other to look at, query and change. Yet a scene file, the undo history and what Stop brings
//! back hold only how they differ from their own file (`Saved::Changed`): a change to that file shows wherever it stands.
//! Godot's instanced scenes with "editable children" are the model. Bevy's own inheritance (`:"file.bsn"`) is another
//! thing: there the entity is the file's root, and Bevy 0.20 can't read it from files yet.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component as Part, Path, PathBuf};
use std::time::SystemTime;

use bevy::prelude::*;
use bevy::reflect::TypeRegistry;
use locus_protocol::{Components, Id, Mode};

use crate::author::Authored;
use crate::edit::{self, Record, Records, Saved};
use crate::execute;
use crate::ids::Ids;
use crate::mode::Game;
use crate::scene;
use crate::script::Project;
use crate::signal;

/// A scene file of the project shown below this entity, by its path in the project, such as "scenes/tree.bsn".
#[derive(Component, Reflect, Clone, Debug, Default)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform, Visibility)]
pub struct Instance(pub String);

/// On an entity that an instance brought: what its file says of it.
#[derive(Component, Clone, Debug)]
pub struct Inner {
    /// The entity with the `Instance`. With scenes in scenes in scenes, the outermost.
    pub instance: Id,
    pub parent: Id,
    pub components: Components,
}

impl Inner {
    /// How `record` differs from the file.
    pub fn change(&self, record: Record) -> Saved {
        let without = self.components.keys();
        Saved::Changed {
            instance: self.instance,
            without: (without.filter(|name| !record.components.contains_key(*name)))
                .cloned()
                .collect(),
            components: (record.components.into_iter())
                .filter(|(name, value)| self.components.get(name) != Some(value))
                .collect(),
        }
    }
}

pub fn check_instance(Instance(file): &mut Instance) -> Result<(), String> {
    let path = Path::new(file);
    let inside = path
        .components()
        .all(|part| matches!(part, Part::Normal(_)));
    // None yet: someone is about to choose it.
    if file.is_empty() || inside && path.extension().is_some_and(|extension| extension == "bsn") {
        return Ok(());
    }
    Err("an instance is a scene file's path inside the project, such as \"scenes/tree.bsn\"".into())
}

/// The scene file a record stands for.
pub fn file_of(components: &Components) -> Option<&str> {
    let file = components.get("Instance")?.as_str()?;
    (!file.is_empty()).then_some(file)
}

/// The id, in the scene it stands in, of an entity of an instance's file. Worked out and never stored, so it is the same in
/// every run. Scene files name entities by it: this function must never change.
pub fn inner_id(instance: Id, id: Id) -> Id {
    // splitmix64. With 52 bits, one scene in a hundred million of 10000 such entities has two that collide.
    let mut hash = instance.0.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ id.0;
    hash = (hash ^ (hash >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    hash = (hash ^ (hash >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    Id(Id::FIRST_INNER.0 | ((hash ^ (hash >> 31)) >> 12))
}

/// What tells one version of a file from the next; `None` when there is no file.
pub type Stamp = Option<(SystemTime, u64)>;

pub fn stamp(project: &Path, file: &str) -> Stamp {
    let about = fs::metadata(project.join(file)).ok()?;
    Some((about.modified().ok()?, about.len()))
}

#[derive(Clone)]
struct Template {
    /// Every entity in full, with those of the scenes that stand in it.
    records: BTreeMap<Id, Record>,
    /// Itself and all that stand in it.
    files: BTreeSet<String>,
    /// Why its newest version can't be read. What stands in the scene is still the last good one.
    trouble: Option<String>,
}

/// The scene files that are or were used as instances since the scene was opened.
#[derive(Resource, Clone, Default)]
pub struct Templates {
    read: BTreeMap<String, Template>,
    stamps: BTreeMap<String, Stamp>,
}

/// What reading a file takes.
#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub project: &'a Path,
    pub kinds: &'a Authored,
    pub registry: &'a TypeRegistry,
}

impl Templates {
    /// Has a file ready to be placed in the scene that is called `scene` in the project.
    pub fn need(&mut self, file: &str, scene: Option<&str>, source: Source) -> Result<(), String> {
        self.read(file, source, &mut Vec::new())?;
        let template = &self.read[file];
        match (&template.trouble, scene) {
            (Some(trouble), _) => Err(trouble.clone()),
            (None, Some(scene)) if template.files.contains(scene) => Err(format!(
                "{file}: it can't stand in {scene}, which stands in it"
            )),
            _ => Ok(()),
        }
    }

    /// All the files that the instances in `records` name.
    pub fn need_all(
        &mut self,
        records: &Records,
        scene: Option<&str>,
        source: Source,
    ) -> Result<(), String> {
        let own = records.values().filter_map(|saved| match saved {
            Some(Saved::Own(record)) => file_of(&record.components),
            _ => None,
        });
        own.collect::<BTreeSet<_>>()
            .into_iter()
            .try_for_each(|file| self.need(file, scene, source))
    }

    /// `above` are the files being read, each standing in the one before.
    fn read(&mut self, file: &str, source: Source, above: &mut Vec<String>) -> Result<(), String> {
        let circle = above.iter().any(|above| above == file);
        above.push(file.into());
        if circle {
            return Err(format!(
                "a scene can't stand in itself: {}",
                above.join(" > ")
            ));
        }
        if !self.read.contains_key(file) {
            // Before the text, so that a change in between is seen as one.
            self.stamps.insert(file.into(), stamp(source.project, file));
            let text =
                fs::read_to_string(source.project.join(file)).map_err(|error| error.to_string());
            let records = text
                .and_then(|text| scene::from_text(&text, source.kinds, source.registry, 0))
                .map_err(|error| format!("{}: {error}", above.join(" > ")))?;
            let mut files = BTreeSet::from([file.to_owned()]);
            for saved in records.values() {
                if let Some(Saved::Own(record)) = saved
                    && let Some(part) = file_of(&record.components)
                {
                    self.read(part, source, above)?;
                    files.extend(self.read[part].files.iter().cloned());
                }
            }
            let placed = self.place(&records, |_| None, |_, _| false).into_iter();
            let template = Template {
                records: placed.map(|(id, placed)| (id, placed.record)).collect(),
                files,
                trouble: None,
            };
            self.read.insert(file.into(), template);
        }
        above.pop();
        Ok(())
    }

    /// Whether the scene called `scene` stands in one of the files these records name.
    pub fn stands_in(&self, scene: &str, records: &Records) -> bool {
        records.values().any(|saved| match saved {
            Some(Saved::Own(record)) => (file_of(&record.components))
                .and_then(|file| self.read.get(file))
                .is_some_and(|template| template.files.contains(scene)),
            _ => false,
        })
    }

    /// The entities that `records` stand for, in full. `live` gives those that are already in the world, and `stays`
    /// tells for an entity whether that file's entities are.
    pub fn place(
        &self,
        records: &Records,
        live: impl Fn(Id) -> Option<Inner>,
        stays: impl Fn(Id, &str) -> bool,
    ) -> BTreeMap<Id, Placed> {
        let mut placed = BTreeMap::new();
        for (id, saved) in records {
            let Some(Saved::Own(record)) = saved else {
                continue;
            };
            let file = file_of(&record.components).filter(|file| !stays(*id, file));
            for (inner, record) in file.iter().flat_map(|file| &self.read[*file].records) {
                let parent = record.parent.map_or(*id, |parent| inner_id(*id, parent));
                let mut components = record.components.clone();
                signal::move_targets(&mut components, *id);
                let inner = (
                    inner_id(*id, *inner),
                    Inner {
                        instance: *id,
                        parent,
                        components,
                    },
                );
                placed.insert(inner.0, Placed::inner(inner.1));
            }
            placed.insert(
                *id,
                Placed {
                    record: record.clone(),
                    inner: None,
                },
            );
        }
        for (id, saved) in records {
            let Some(Saved::Changed {
                instance,
                components,
                without,
            }) = saved
            else {
                continue;
            };
            let Some(mut entity) = placed.remove(id).or_else(|| live(*id).map(Placed::inner))
            else {
                warn!(
                    "the file of the instance {} no longer has the entity {}: what was changed on it is dropped",
                    instance.0, id.0
                );
                continue;
            };
            entity.record.components.extend(components.clone());
            entity
                .record
                .components
                .retain(|name, _| !without.contains(name));
            placed.insert(*id, entity);
        }
        // Those below an entity that is gone from its file stay with the instance.
        let lost: Vec<(Id, Id)> = (placed.iter())
            .filter_map(|(id, placed)| Some((*id, placed.record.parent?)))
            .filter(|(_, parent)| !placed.contains_key(parent))
            .collect();
        for (id, parent) in lost {
            if let Some(Some(Saved::Changed { instance, .. })) = records.get(&parent)
                && live(parent).is_none()
                && let Some(placed) = placed.get_mut(&id)
            {
                placed.record.parent = Some(*instance);
            }
        }
        placed
    }
}

/// An entity to be put into the world.
pub struct Placed {
    pub record: Record,
    pub inner: Option<Inner>,
}

impl Placed {
    fn inner(inner: Inner) -> Self {
        Self {
            record: Record {
                parent: Some(inner.parent),
                components: inner.components.clone(),
            },
            inner: Some(inner),
        }
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Templates>()
        .add_systems(PreUpdate, refresh.before(execute::work));
}

/// The scene called by its path in the project, as instances name it; `None` for one outside.
pub fn name_in(project: &Path, scene: &Path) -> Option<String> {
    // The file may not be there yet.
    let directory: PathBuf = scene.parent()?.canonicalize().ok()?;
    let path = directory.join(scene.file_name()?);
    let name = path.strip_prefix(project.canonicalize().ok()?).ok()?;
    Some(name.to_str()?.to_owned())
}

/// Shows the new versions of the files that changed. While a game runs it waits for the end.
pub fn refresh(world: &mut World) {
    if world.resource::<Game>().mode() != Mode::Edit {
        return;
    }
    let project = world.resource::<Project>().0.clone();
    let mut templates = world.resource::<Templates>().clone_if_changed(&project);
    let Some((templates, changed)) = &mut templates else {
        return;
    };
    let old = world.resource::<Templates>();
    let registry = world.resource::<AppTypeRegistry>().read();
    let source = Source {
        project: &project,
        kinds: world.resource(),
        registry: &registry,
    };
    for file in changed.iter() {
        if let Err(trouble) = templates.read(file, source, &mut Vec::new()) {
            error!("the scene {file} stays as it was: {trouble}");
            let last = Template {
                trouble: Some(trouble),
                ..old.read[file].clone()
            };
            templates.read.insert(file.clone(), last);
        }
    }
    drop(registry);
    // How the entities differ from the old version is asked before the new one is there.
    let records = edit::read_all(world);
    world.insert_resource(std::mem::take(templates));
    edit::replace_all(world, &records);
}

impl Templates {
    /// Without what is to be read anew, and that by name; `None` if nothing is.
    fn clone_if_changed(&self, project: &Path) -> Option<(Self, Vec<String>)> {
        let mut stamps = self.stamps.iter();
        stamps.find(|(file, was)| stamp(project, file) != **was)?;
        let now: BTreeMap<String, Stamp> = (self.stamps.keys())
            .map(|file| (file.clone(), stamp(project, file)))
            .collect();
        let is_changed = |template: &Template| {
            template
                .files
                .iter()
                .any(|file| now.get(file) != self.stamps.get(file))
        };
        let changed = self
            .read
            .iter()
            .filter(|(_, template)| is_changed(template) || template.trouble.is_some());
        let changed: Vec<String> = changed.map(|(file, _)| file.clone()).collect();
        let mut kept = self.clone();
        kept.read.retain(|file, _| !changed.contains(file));
        kept.stamps = now;
        Some((kept, changed))
    }
}

/// Takes the entities of a file that an entity stops standing for out of the scene. They are to be despawned once all that
/// moved away from below them has.
pub fn outgrown(world: &mut World, records: &Records) -> Vec<Entity> {
    let mut old = Vec::new();
    for (id, saved) in records {
        let Some(entity) = world.resource::<Ids>().get(*id) else {
            continue;
        };
        if let Some(Saved::Own(record)) = saved
            && let Some(Instance(now)) = world.get(entity)
            && Some(now.as_str()) != file_of(&record.components)
        {
            let children = world.get::<Children>(entity).into_iter().flatten();
            old.extend(children.filter(|child| world.get::<Inner>(**child).is_some()));
        }
    }
    let mut below = old.clone();
    while let Some(entity) = below.pop() {
        below.extend(world.get::<Children>(entity).into_iter().flatten());
        if world.get::<Inner>(entity).is_some() {
            world.entity_mut(entity).remove::<crate::ids::SceneId>();
        }
    }
    old
}
