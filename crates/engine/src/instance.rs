//! Files in scenes: an entity with an `Instance` stands for a scene file, whose entities appear below it, and one with a
//! `Model` for a glTF file, whose nodes do.
//!
//! They are entities like any other to look at, query and change. Yet a scene file, the undo history and what Stop brings
//! back hold only how they differ from their own file (`Saved::Changed`): a change to that file shows wherever it stands.
//! Godot's instanced scenes with "editable children" are the model. Bevy's own inheritance (`:"file.bsn"`) is another
//! thing: there the entity is the file's root, and Bevy 0.20 can't read it from files yet.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use bevy::gltf::Gltf;
use bevy::prelude::*;
use bevy::reflect::TypeRegistry;
use locus_protocol::{Animation, CommandError, Components, Id, Mode, Place};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::animation::Clip;
use crate::author::Authored;
use crate::bones::{self, Bones, Skeleton};
use crate::cells;
use crate::edit::{self, History, Record, Records, Saved};
use crate::ids::{Ids, SceneId};
use crate::mode::{self, Game};
use crate::model::{self, Model};
use crate::scene;
use crate::script::{Project, inside};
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
    /// The entity with the `Instance` or the `Model`. With scenes in scenes in scenes, the outermost.
    pub instance: Id,
    /// Its id in the file that has it itself. Those of one file come in the order in which they were made.
    pub own: Id,
    pub parent: Id,
    /// Most of a file's entities say the same wherever it stands, and share this.
    pub components: Arc<Components>,
    pub node: Option<Node>,
}

/// Which node of which model an entity is.
#[derive(Clone, Copy, Debug)]
pub struct Node {
    /// The entity with the `Model`; `None` for the one that stands for this file.
    pub model: Option<Id>,
    /// Its id in the model's file.
    pub key: Id,
}

impl Inner {
    /// The names of the components in which an entity that is now so differs from the file.
    pub fn changed(&self, now: &Components) -> Vec<String> {
        let other = (now.iter()).filter(|(name, value)| self.components.get(*name) != Some(value));
        let gone = self.components.keys();
        let gone = gone.filter(|name| !now.contains_key(*name));
        other.map(|(name, _)| name).chain(gone).cloned().collect()
    }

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
    // None yet: someone is about to choose it.
    if file.is_empty()
        || inside(path) && path.extension().is_some_and(|extension| extension == "bsn")
    {
        return Ok(());
    }
    Err("an instance is a scene file's path inside the project, such as \"scenes/tree.bsn\"".into())
}

/// The file a record stands for, by its path in the project. A model's may go on with the scene it means.
pub fn file_of(components: &Components) -> Option<String> {
    let path = |name| components.get(name).and_then(|value| value.as_str());
    file(path("Instance"), path("Model"))
}

/// The same of an entity in the world.
pub fn file_at(world: &World, entity: Entity) -> Option<String> {
    let scene = world.get(entity).map(|Instance(file)| file.as_str());
    file(scene, world.get(entity).map(|Model(path)| path.as_str()))
}

fn file(scene: Option<&str>, model: Option<&str>) -> Option<String> {
    let scene = scene.filter(|file| !file.is_empty()).map(str::to_owned);
    scene.or_else(|| model.filter(|path| !path.is_empty()).map(model::name_of))
}

/// Refuses components that can't go together on one entity.
pub fn check_one(components: &Components) -> Result<(), String> {
    let shows = |name| (components.get(name)).is_some_and(|value| value.as_str() != Some(""));
    if shows("Instance") && shows("Model") {
        return Err(
            "an entity shows an Instance or a Model, not both: put one of them on a child".into(),
        );
    }
    if shows("Solid") && shows("Trigger") {
        return Err(
            "a Trigger is solid to nobody: take the Solid off, or put one of them on a child"
                .into(),
        );
    }
    let body = components.get("RigidBody").and_then(|body| body.as_str());
    if shows("Character") && body != Some("Kinematic") {
        return Err(
            "a Character moves by its own rules, not by forces: its RigidBody is \"Kinematic\""
                .into(),
        );
    }
    Ok(())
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
    let file = file.split_once('#').map_or(file, |(file, _)| file);
    let about = fs::metadata(project.join(file)).ok()?;
    Some((about.modified().ok()?, about.len()))
}

#[derive(Clone)]
struct InFile {
    parent: Option<Id>,
    components: Arc<Components>,
}

#[derive(Clone)]
struct Template {
    /// Every entity in full, with its id in its own file, and with those of the files that stand in it.
    records: BTreeMap<Id, (InFile, Option<Node>, Id)>,
    /// Itself and all that stand in it, or that a model needs beside it.
    files: BTreeSet<String>,
    /// A model's animations.
    clips: Vec<Arc<Clip>>,
    /// A model's bones.
    skeleton: Option<Arc<Skeleton>>,
    /// What a model calls its materials.
    materials: Vec<String>,
    /// Keeps what a model looks like loaded while the scene may need it.
    _look: Option<Handle<Gltf>>,
    /// Where its file has the nodes that `show_live` has put elsewhere.
    moved: BTreeMap<Id, Value>,
    /// Why its newest version can't be read. What stands in the scene is still the last good one.
    trouble: Option<String>,
}

/// The files that are or were used in the scene since it was opened.
#[derive(Resource, Clone, Default)]
pub struct Templates {
    read: BTreeMap<String, Arc<Template>>,
    stamps: BTreeMap<String, Stamp>,
}

/// A node as a model's file has it.
pub struct FileNode {
    pub name: String,
    pub above: Option<Id>,
    /// Seen from the one above.
    pub place: Transform,
}

/// What reading a file takes.
#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub project: &'a Path,
    pub kinds: &'a Authored,
    pub registry: &'a TypeRegistry,
    pub assets: &'a AssetServer,
}

impl Templates {
    /// Takes what was read in a copy of these and is not in them. Whether now both have the same.
    pub fn add_missing(&mut self, copy: Self) -> bool {
        let mut is_same = true;
        for (file, template) in copy.read {
            let own = (self.read.entry(file)).or_insert_with(|| template.clone());
            is_same &= Arc::ptr_eq(own, &template);
        }
        for (file, stamp) in copy.stamps {
            self.stamps.entry(file).or_insert(stamp);
        }
        is_same
    }

    /// The animations of a file, if it is in use.
    pub fn clips(&self, file: &str) -> Option<&[Arc<Clip>]> {
        Some(&self.read.get(file)?.clips)
    }

    /// The bones of a model's file, if it is in use and has any.
    pub fn skeleton(&self, file: &str) -> Option<Arc<Skeleton>> {
        self.read.get(file)?.skeleton.clone()
    }

    /// What a model's file calls its materials, if it is in use.
    pub fn materials(&self, file: &str) -> Option<&[String]> {
        Some(&self.read.get(file)?.materials)
    }

    pub fn has_node(&self, file: &str, key: Id) -> bool {
        let template = self.read.get(file);
        template.is_some_and(|template| template.records.contains_key(&key))
    }

    /// Where a node is as its file has it, seen from the one above.
    pub fn transform(&self, file: &str, key: Id) -> Option<Transform> {
        #[derive(Deserialize)]
        struct Place {
            translation: Vec3,
            rotation: Quat,
            scale: Vec3,
        }
        let (record, ..) = self.read.get(file)?.records.get(&key)?;
        let place = Place::deserialize(record.components.get("Transform")?).ok()?;
        Some(Transform {
            translation: place.translation,
            rotation: place.rotation,
            scale: place.scale,
        })
    }

    /// All nodes of a model's file, by their ids in it.
    pub fn nodes(&self, file: &str) -> BTreeMap<Id, FileNode> {
        let records = self.read.get(file).into_iter().flat_map(|of| &of.records);
        let node = |(key, (record, ..)): (&Id, &(InFile, _, _))| {
            let node = FileNode {
                name: record.components.get("Name")?.as_str()?.to_owned(),
                above: record.parent,
                place: self.transform(file, *key)?,
            };
            Some((*key, node))
        };
        records.filter_map(node).collect()
    }

    /// How many nodes of a file have a component.
    pub fn having(&self, file: &str, component: &str) -> usize {
        let records = self
            .read
            .get(file)
            .into_iter()
            .flat_map(|of| of.records.values());
        let has = records.filter(|(record, ..)| record.components.contains_key(component));
        has.count()
    }

    pub fn node_names(&self, file: &str) -> Vec<&str> {
        let records = self
            .read
            .get(file)
            .into_iter()
            .flat_map(|of| of.records.values());
        let names = records.filter_map(|(record, ..)| record.components.get("Name")?.as_str());
        let mut names: Vec<&str> = names.collect();
        names.sort_unstable();
        names
    }

    /// The files that one of them is made of, itself among them.
    pub fn files(&self, file: &str) -> impl Iterator<Item = &String> {
        self.read[file].files.iter()
    }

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
            .try_for_each(|file| self.need(&file, scene, source))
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
            let within = |error| format!("{}: {error}", above.join(" > "));
            let mut files = BTreeSet::from([file.to_owned()]);
            let (records, clips, skeleton, materials, look) = if model::is_model(file) {
                let model = model::read(file, source).map_err(within)?;
                for beside in model.beside {
                    let stamp = stamp(source.project, &beside);
                    self.stamps.insert(beside.clone(), stamp);
                    files.insert(beside);
                }
                (
                    model.records,
                    model.clips,
                    model.skeleton,
                    model.materials,
                    Some(model.look),
                )
            } else {
                let text = fs::read_to_string(source.project.join(file));
                let records = (text.map_err(|error| error.to_string()))
                    .and_then(|text| scene::from_text(&text, source.kinds, source.registry, 0))
                    .map_err(within)?;
                (records, Vec::new(), None, Vec::new(), None)
            };
            let has_cells = |saved: &Option<Saved>| matches!(saved, Some(Saved::Own(record)) if record.components.contains_key("Cells"));
            if records.values().any(has_cells) {
                return Err(within(
                    "it has Cells, and such a world can't stand in another scene".into(),
                ));
            }
            for saved in records.values() {
                if let Some(Saved::Own(record)) = saved
                    && let Some(part) = file_of(&record.components)
                {
                    self.read(&part, source, above)?;
                    files.extend(self.read[&part].files.iter().cloned());
                }
            }
            let part = |(id, Placed { record, inner })| {
                let (node, own) = match inner {
                    Some(inner) => (inner.node, inner.own),
                    None => {
                        let node = Node {
                            model: None,
                            key: id,
                        };
                        (look.is_some().then_some(node), id)
                    }
                };
                let in_file = InFile {
                    parent: record.parent,
                    components: Arc::new(record.components),
                };
                (id, (in_file, node, own))
            };
            let placed = self.place(&records, |_| None, |_, _| false).into_iter();
            let template = Template {
                records: placed.map(part).collect(),
                files,
                clips,
                skeleton,
                materials,
                _look: look.clone(),
                moved: BTreeMap::new(),
                trouble: None,
            };
            self.read.insert(file.into(), Arc::new(template));
        }
        above.pop();
        Ok(())
    }

    /// Whether the scene called `scene` stands in one of the files these records name.
    pub fn stands_in(&self, scene: &str, records: &Records) -> bool {
        records.values().any(|saved| match saved {
            Some(Saved::Own(record)) => (file_of(&record.components))
                .and_then(|file| self.read.get(&file))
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
            for (inner, (record, node, own)) in
                file.iter().flat_map(|file| &self.read[file].records)
            {
                let parent = record.parent.map_or(*id, |parent| inner_id(*id, parent));
                let mut components = Components::clone(&record.components);
                signal::move_targets(&mut components, *id);
                let is_same = components == *record.components;
                let brought = Inner {
                    instance: *id,
                    own: *own,
                    parent,
                    components: match is_same {
                        true => record.components.clone(),
                        false => Arc::new(components.clone()),
                    },
                    node: node.map(|node| Node {
                        model: Some(node.model.map_or(*id, |model| inner_id(*id, model))),
                        key: node.key,
                    }),
                };
                let parent = Some(parent);
                let entity = Placed {
                    record: Record { parent, components },
                    inner: Some(brought),
                };
                placed.insert(inner_id(*id, *inner), entity);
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
                let stands = (records.get(instance)).and_then(|saved| match saved {
                    Some(Saved::Own(record)) => file_of(&record.components),
                    _ => None,
                });
                let changed: Vec<&String> = components.keys().chain(without).collect();
                warn!(
                    "{} no longer has the entity {} below entity {}, or has it by another name: what was changed on it here is dropped, {changed:?}. The scene's file keeps it until the scene is saved",
                    stands.unwrap_or_default(),
                    id.0,
                    instance.0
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
                components: Components::clone(&inner.components),
            },
            inner: Some(inner),
        }
    }
}

pub fn plugin(app: &mut App) {
    // `model` says when `refresh` runs.
    app.init_resource::<Templates>();
}

/// The scene called by its path in the project, as instances name it; `None` for one outside.
pub fn name_in(project: &Path, scene: &Path) -> Option<String> {
    // The file may not be there yet.
    let directory: PathBuf = scene.parent()?.canonicalize().ok()?;
    let path = directory.join(scene.file_name()?);
    let name = path.strip_prefix(project.canonicalize().ok()?).ok()?;
    Some(name.to_str()?.to_owned())
}

/// Shows the new versions of the files that changed. While a game runs scenes wait for its end, and models don't.
pub fn refresh(world: &mut World) {
    let editing = world.resource::<Game>().mode() == Mode::Edit;
    let project = world.resource::<Project>().0.clone();
    let shows = |file: &str| editing || model::is_model(file);
    let templates = (world.resource::<Templates>()).clone_if_changed(&project, shows);
    let Some((mut templates, changed)) = templates else {
        return;
    };
    let old = world.resource::<Templates>();
    let registry = world.resource::<AppTypeRegistry>().read();
    let source = Source {
        project: &project,
        kinds: world.resource(),
        registry: &registry,
        assets: world.resource(),
    };
    let mut renewed = Vec::new();
    for file in changed {
        match templates.read(&file, source, &mut Vec::new()) {
            Ok(()) => renewed.push(file),
            Err(trouble) => {
                let last = Template::clone(&old.read[&file]);
                if last.trouble.as_ref() != Some(&trouble) {
                    error!("{file} stays as it was: {trouble}");
                }
                let trouble = Some(trouble);
                (templates.read).insert(file, Arc::new(Template { trouble, ..last }));
            }
        }
    }
    drop(registry);
    // How the entities differ from the old version is asked before the new one is there.
    let records = editing.then(|| (edit::read_all(world), cells::store(world)));
    let old = std::mem::replace(&mut *world.resource_mut::<Templates>(), templates);
    if renewed.is_empty() {
        return;
    }
    match records {
        Some((records, cells)) => cells::show(world, &records, cells),
        None => renew(world, &old, &renewed),
    }
    for file in renewed.iter().filter(|file| model::is_model(file)) {
        model::reload(world, file);
    }
}

/// Brings new versions of files into a running game. What the game or its scripts changed stays, and what they took away
/// stays away.
fn renew(world: &mut World, old: &Templates, renewed: &[String]) {
    mode::finish_easing(world);
    bones::open_all(world);
    for id in world.resource::<Ids>().all() {
        let live = |id: Id| world.resource::<Ids>().whole(id);
        let inner = |id: Id| world.get::<Inner>(live(id)?);
        let Some(entity) = live(id).filter(|_| inner(id).is_none()) else {
            continue;
        };
        let Some(file) = file_at(world, entity).filter(|file| renewed.contains(file)) else {
            continue;
        };
        let before: BTreeSet<Id> = (old.read[&file].records.keys())
            .map(|part| inner_id(id, *part))
            .collect();
        let there: Vec<Id> = (before.iter().copied())
            .filter(|part| inner(*part).is_some())
            .collect();
        let records: Records = (there.iter().chain([&id]))
            .map(|part| (*part, edit::save(world, *part)))
            .collect();
        let mut made = (world.resource::<Templates>()).place(&records, |_| None, |_, _| false);
        made.retain(|part, _| !before.contains(part) || there.contains(part));
        let gone = there.iter().filter(|part| !made.contains_key(part));
        let gone: Vec<Entity> = gone.filter_map(|part| live(*part)).collect();
        for entity in &gone {
            world.entity_mut(*entity).remove::<SceneId>();
        }
        edit::realise(world, &records, &made, gone);
    }
    world.resource_mut::<History>().revision += 1;
}

/// The `Live` command: moves nodes of a model as a new version of its file would, but in the templates and the entities only.
pub fn show_live(
    world: &mut World,
    model: &str,
    nodes: &BTreeMap<String, Place>,
) -> Result<(), CommandError> {
    let registry = world.resource::<AppTypeRegistry>().clone();
    let kind = world.resource::<Authored>().find(PLACE)?;
    let normal = |(name, place): (&String, &Place)| {
        let value = kind.normalise(&registry.read(), &json!(place))?;
        Ok((model::key(name), value))
    };
    let wanted = (nodes.iter().map(normal)).collect::<Result<_, CommandError>>()?;
    if world.resource::<Game>().mode() != Mode::Edit {
        mode::finish_easing(world);
        bones::open_all(world);
    }
    let file = model::name_of(model);
    let moves = world.resource_mut::<Templates>().move_nodes(&file, &wanted);
    if moves.is_empty() {
        return Ok(());
    }
    let runs = world.resource::<Game>().mode() != Mode::Edit;
    let ids = world.resource::<Ids>();
    let mut inners = world.try_query::<(&SceneId, &Inner)>().expect("known");
    let mut made = BTreeMap::new();
    let mut models: BTreeMap<Id, Option<String>> = BTreeMap::new();
    for (id, inner) in inners.iter(world) {
        let Some(Node {
            model: Some(of),
            key,
        }) = inner.node
        else {
            continue;
        };
        let file = (models.entry(of)).or_insert_with(|| file_at(world, ids.whole(of)?));
        let Some(Move { from, to }) = (file.as_ref()).and_then(|file| moves.get(file)?.get(&key))
        else {
            continue;
        };
        // The scene that stands in this one has it elsewhere.
        if inner.components.get(PLACE) != Some(from) {
            continue;
        }
        let mut inner = inner.clone();
        Arc::make_mut(&mut inner.components).insert(PLACE.into(), to.clone());
        let mut record = edit::read(world, id.0).expect("it has an id");
        let is_thrown = runs && record.components.get("RigidBody") == Some(&json!("Dynamic"));
        if record.components.get(PLACE) == Some(from) && !is_thrown {
            record.components.insert(PLACE.into(), to.clone());
        }
        let inner = Some(inner);
        made.insert(id.0, Placed { record, inner });
    }
    edit::realise(world, &Records::new(), &made, Vec::new());
    world.resource_mut::<History>().revision += 1;
    Ok(())
}

const PLACE: &str = "Transform";

/// What a node's place becomes that was so.
struct Move {
    from: Value,
    to: Value,
}

impl Templates {
    /// Puts these nodes of a model's file there, and the others back. Gives what changed, by the file with its scene and the
    /// node.
    fn move_nodes(
        &mut self,
        file: &str,
        wanted: &BTreeMap<Id, Value>,
    ) -> BTreeMap<String, BTreeMap<Id, Move>> {
        let mut moves: BTreeMap<String, BTreeMap<Id, Move>> = BTreeMap::new();
        for (name, template) in &mut self.read {
            if name.split('#').next() != Some(file) {
                continue;
            }
            let template = Arc::make_mut(template);
            let in_file = std::mem::take(&mut template.moved);
            let mut goals = in_file.clone();
            goals.extend(wanted.clone());
            for (key, goal) in goals {
                let Some((record, ..)) = template.records.get_mut(&key) else {
                    continue;
                };
                let components = Arc::make_mut(&mut record.components);
                let now = components.get_mut(PLACE).expect("every node has one");
                let from = std::mem::replace(now, goal.clone());
                if wanted.contains_key(&key) {
                    let in_file = in_file.get(&key).unwrap_or(&from);
                    template.moved.insert(key, in_file.clone());
                }
                if from != goal {
                    let of = moves.entry(name.clone()).or_default();
                    of.insert(key, Move { from, to: goal });
                }
            }
        }
        if moves.is_empty() {
            return moves;
        }
        // Those that stand in scenes which stand in this one.
        for template in (self.read.iter_mut())
            .filter(|(name, _)| !model::is_model(name))
            .map(|(_, template)| Arc::make_mut(template))
        {
            let models: BTreeMap<Id, String> = (template.records.iter())
                .filter_map(|(id, (record, ..))| Some((*id, file_of(&record.components)?)))
                .collect();
            for (record, node, _) in template.records.values_mut() {
                if let Some(Node {
                    model: Some(of),
                    key,
                }) = node
                    && let Some(Move { from, to }) =
                        (models.get(of)).and_then(|file| moves.get(file)?.get(key))
                    && record.components.get(PLACE) == Some(from)
                {
                    let components = Arc::make_mut(&mut record.components);
                    components.insert(PLACE.into(), to.clone());
                }
            }
        }
        moves
    }

    /// Without what is to be read anew, and that by name; `None` if nothing is. Only of files that `shows` lets through.
    fn clone_if_changed(
        &self,
        project: &Path,
        shows: impl Fn(&str) -> bool,
    ) -> Option<(Self, Vec<String>)> {
        let mut stamps = self.stamps.iter().filter(|(file, _)| shows(file));
        stamps.find(|(file, was)| stamp(project, file) != **was)?;
        let now: BTreeMap<String, Stamp> = (self.stamps.iter())
            .map(|(file, was)| match shows(file) {
                true => (file.clone(), stamp(project, file)),
                false => (file.clone(), *was),
            })
            .collect();
        let is_changed = |template: &Template| {
            template
                .files
                .iter()
                .any(|file| now.get(file) != self.stamps.get(file))
        };
        let changed = self.read.iter().filter(|(file, template)| {
            is_changed(template) || template.trouble.is_some() && shows(file)
        });
        let changed: Vec<String> = changed.map(|(file, _)| file.clone()).collect();
        let mut kept = self.clone();
        kept.read.retain(|file, _| !changed.contains(file));
        kept.stamps = now;
        Some((kept, changed))
    }
}

/// The names of the animations that an entity's model has.
pub fn animations(world: &World, id: Id) -> Result<Vec<Animation>, CommandError> {
    let entity = (world.resource::<Ids>().get(id)).ok_or(CommandError::NoEntity(id))?;
    let path = (entity.whole()).and_then(|entity| world.get(entity));
    let path = path.map(|Model(path)| path.as_str());
    let path = path.ok_or_else(|| CommandError::NoComponent("Model".into()))?;
    Ok(match path {
        "" => Vec::new(),
        path => {
            let template = &world.resource::<Templates>().read[&model::name_of(path)];
            (template.clips.iter())
                .map(|clip| clip.about.clone())
                .collect()
        }
    })
}

/// Takes the entities of a file that an entity stops standing for out of the scene. They are to be despawned once all that
/// moved away from below them has.
pub fn outgrown(world: &mut World, records: &Records) -> Vec<Entity> {
    let mut old = Vec::new();
    for (id, saved) in records {
        let Some(entity) = world.resource::<Ids>().whole(*id) else {
            continue;
        };
        if let Some(Saved::Own(record)) = saved
            && let now = file_at(world, entity)
            && now.is_some()
            && now != file_of(&record.components)
        {
            let children = world.get::<Children>(entity).into_iter().flatten();
            old.extend(children.filter(|child| world.get::<Inner>(**child).is_some()));
            // With those that are folded.
            world.entity_mut(entity).remove::<Bones>();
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
