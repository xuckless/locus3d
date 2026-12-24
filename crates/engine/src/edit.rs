//! Edits of the scene, as data. An edit is worked out on records of the entities it touches; only when all of it is right
//! are the new records put into the world. Undo, redo, stop and open put records into the world the same way.

use std::collections::BTreeMap;

use bevy::prelude::*;
use bevy::reflect::TypeRegistry;
use locus_protocol::{Command, CommandError, Components, Entity as Shown, Id, Mode, Reply};
use serde_json::{Value, json};

use crate::animation;
use crate::author::{Authored, component_of};
use crate::effect;
use crate::ids::{Ids, SceneId};
use crate::instance::{self, Inner, Placed, Source, Templates};
use crate::look::Selection;
use crate::material::{self, Texts};
use crate::mode::Game;
use crate::scene::SceneFile;
use crate::script::Project;
use crate::signal;
use crate::terrain::{self, Squares};

/// An entity as people and agents made it.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub parent: Option<Id>,
    pub components: Components,
}

/// An entity as scene files and the history hold it.
#[derive(Clone, Debug, PartialEq)]
pub enum Saved {
    Own(Record),
    /// One that an instance brings: only how it differs from its own file.
    Changed {
        instance: Id,
        components: Components,
        /// The components it has in its file and not here.
        without: Vec<String>,
    },
}

/// Entities by id; `None` for one that is not there.
pub type Records = BTreeMap<Id, Option<Saved>>;

/// What an edit changes, as it is before or after it.
#[derive(Clone, Default, PartialEq)]
pub struct State {
    pub records: Records,
    /// Of the pictures of terrains.
    pub ground: Squares,
    pub materials: Texts,
}

struct Edit {
    before: State,
    after: State,
}

impl Edit {
    /// `None` if nothing changed.
    fn new(mut before: State, mut after: State) -> Option<Self> {
        // Made and unmade within one edit.
        let was_there = |id: &Id| before.records[id].is_some();
        (after.records).retain(|id, record| record.is_some() || was_there(id));
        (before.records).retain(|id, _| after.records.contains_key(id));
        (before != after).then_some(Self { before, after })
    }

    /// Both as one.
    fn then(mut self, next: Self) -> Option<Self> {
        for (id, record) in next.before.records {
            self.before.records.entry(id).or_insert(record);
        }
        for (place, square) in next.before.ground {
            self.before.ground.entry(place).or_insert(square);
        }
        for (file, text) in next.before.materials {
            self.before.materials.entry(file).or_insert(text);
        }
        self.after.records.extend(next.after.records);
        self.after.ground.extend(next.after.ground);
        self.after.materials.extend(next.after.materials);
        Self::new(self.before, self.after)
    }

    /// Whether it is of what saving the scene writes. Material files are written at once.
    fn is_of_scene(&self) -> bool {
        !self.after.records.is_empty() || !self.after.ground.is_empty()
    }
}

/// Edits of one client that follow each other with the same number are one step to undo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gesture {
    pub client: u64,
    pub number: u64,
}

#[derive(Resource)]
pub struct History {
    edits: Vec<Edit>,
    /// How many of `edits` are done; the rest are undone.
    done: usize,
    /// The value of `done` at which the scene is as in its file, if it can still be reached.
    saved: Option<usize>,
    /// The gesture that the last edit is of, while it may still go on. Every edit is then done.
    gesture: Option<Gesture>,
    /// Grows with every change to the scene, played or edited.
    pub revision: u64,
}

impl Default for History {
    /// Of an empty scene, which has nothing to save.
    fn default() -> Self {
        Self {
            edits: Vec::new(),
            done: 0,
            saved: Some(0),
            gesture: None,
            revision: 0,
        }
    }
}

impl History {
    /// For a scene just opened, made or saved.
    pub fn restart(&mut self) {
        *self = Self {
            revision: self.revision,
            ..default()
        };
    }

    pub fn mark_saved(&mut self) {
        self.saved = Some(self.done);
        // The file holds the scene as it is between two steps.
        self.gesture = None;
    }

    pub fn unsaved(&self) -> bool {
        self.saved.is_none_or(|saved| {
            let between = saved.min(self.done)..saved.max(self.done);
            self.edits[between].iter().any(Edit::is_of_scene)
        })
    }

    pub fn can_undo(&self) -> bool {
        self.done > 0
    }

    pub fn can_redo(&self) -> bool {
        self.done < self.edits.len()
    }

    fn push(&mut self, edit: Edit, gesture: Option<Gesture>) {
        if !self.unsaved() {
            self.saved = Some(self.done);
        }
        self.edits.truncate(self.done);
        self.saved = self.saved.filter(|saved| *saved <= self.done);
        let begun = self.gesture.take().filter(|begun| Some(*begun) == gesture);
        let edit = match begun.and_then(|_| self.edits.pop()) {
            Some(first) => first.then(edit),
            None => Some(edit),
        };
        // Without one the gesture is back where it began.
        if let Some(edit) = edit {
            self.edits.push(edit);
            self.gesture = gesture;
        }
        self.done = self.edits.len();
    }
}

/// The edits being worked out: the world as it is, under the records they have changed so far.
struct Draft<'w> {
    world: &'w World,
    registry: &'w TypeRegistry,
    kinds: &'w Authored,
    changed: BTreeMap<Id, Option<Record>>,
    next: u64,
    templates: &'w mut Templates,
}

impl Draft<'_> {
    /// What the file of an instance says of the entity, if one brought it.
    fn inner(&self, id: Id) -> Option<&Inner> {
        self.world.get(self.world.resource::<Ids>().get(id)?)
    }

    /// Refuses what the difference to a file can't hold.
    fn part_of_scene(&self, inner: &Inner) -> CommandError {
        let ids = self.world.resource::<Ids>();
        let file = (ids.get(inner.instance)).and_then(|of| instance::file_at(self.world, of));
        CommandError::PartOfScene {
            instance: inner.instance,
            scene: file.unwrap_or_default(),
        }
    }

    /// Whether the entity may be deleted or moved. In a game everything may: Stop puts the scene back.
    fn is_free(&self, id: Id) -> Result<(), CommandError> {
        let editing = self.world.resource::<Game>().mode() == Mode::Edit;
        match self.inner(id).filter(|_| editing) {
            Some(inner) => Err(self.part_of_scene(inner)),
            None => Ok(()),
        }
    }

    fn doom(&mut self, id: Id) {
        let mut doomed = vec![id];
        while let Some(id) = doomed.pop() {
            doomed.extend(self.children(id));
            self.changed.insert(id, None);
        }
    }

    fn record(&self, id: Id) -> Result<Record, CommandError> {
        let changed = self.changed.get(&id).cloned();
        changed
            .unwrap_or_else(|| read(self.world, id))
            .ok_or(CommandError::NoEntity(id))
    }

    fn put(&mut self, id: Id, record: Record) -> Result<(), CommandError> {
        instance::check_one(&record.components).map_err(CommandError::BadValue)?;
        let was = self.record(id).ok();
        let file = instance::file_of(&record.components);
        if file
            != was
                .as_ref()
                .and_then(|was| instance::file_of(&was.components))
        {
            if let Some(inner) = self.inner(id) {
                return Err(self.part_of_scene(inner));
            }
            if let Some(file) = file {
                let Project(project) = self.world.resource();
                let scene = self.world.resource::<SceneFile>().0.as_ref();
                let scene = scene.and_then(|scene| instance::name_in(project, scene));
                let source = Source {
                    project,
                    kinds: self.kinds,
                    registry: self.registry,
                    assets: self.world.resource(),
                };
                (self.templates.need(&file, scene.as_deref(), source))
                    .map_err(CommandError::File)?;
            }
            for child in self.children(id) {
                if self.inner(child).is_some() {
                    self.doom(child);
                }
            }
        }
        let plays = |record: &Record| {
            ["Animation", "AnimationGraph", "Feet", "Ragdoll", "Model"]
                .map(|name| record.components.get(name).cloned())
        };
        if was.as_ref().map(plays) != Some(plays(&record)) {
            let Project(project) = self.world.resource();
            animation::check(self.templates, project, &record.components)
                .map_err(CommandError::BadValue)?;
        }
        let looks = |record: &Record| {
            ["Material", "Model", "Terrain"].map(|name| record.components.get(name).cloned())
        };
        if was.as_ref().map(looks) != Some(looks(&record)) {
            let Project(project) = self.world.resource();
            material::check(self.registry, self.templates, project, &record.components)
                .map_err(CommandError::BadValue)?;
        }
        let effect = |record: &Record| record.components.get("Effect").cloned();
        if was.as_ref().map(effect) != Some(effect(&record)) {
            let Project(project) = self.world.resource();
            effect::check(self.registry, project, &record.components)
                .map_err(CommandError::BadValue)?;
        }
        self.changed.insert(id, Some(record));
        Ok(())
    }

    fn children(&self, parent: Id) -> Vec<Id> {
        let entity = self.world.resource::<Ids>().get(parent);
        let in_world = entity.and_then(|entity| self.world.get::<Children>(entity));
        let in_world = (in_world.into_iter().flatten())
            .filter_map(|child| self.world.get::<SceneId>(*child))
            .map(|id| id.0)
            .filter(|id| !self.changed.contains_key(id));
        let is_child = |record: &Option<Record>| {
            record
                .as_ref()
                .is_some_and(|record| record.parent == Some(parent))
        };
        let changed = self.changed.iter().filter(|(_, record)| is_child(record));
        in_world.chain(changed.map(|(id, _)| *id)).collect()
    }

    /// Puts components on a record, with those that come along where they are missing.
    fn add(&self, record: &mut Record, components: &Components) -> Result<(), CommandError> {
        for (name, value) in components {
            let kind = self.kinds.find(name)?;
            let value = kind.normalise(self.registry, value)?;
            record.components.insert(kind.name.into(), value);
            for (name, value) in &kind.brings {
                if !components.contains_key(name) {
                    record
                        .components
                        .entry(name.clone())
                        .or_insert_with(|| value.clone());
                }
            }
        }
        Ok(())
    }

    fn edit(&mut self, command: &Command) -> Result<Reply, CommandError> {
        match command {
            Command::Spawn { components, parent } => {
                if let Some(parent) = parent {
                    self.record(*parent)?;
                }
                let mut record = Record {
                    parent: *parent,
                    components: Components::new(),
                };
                self.add(&mut record, components)?;
                complete(&mut record.components, self.kinds, self.registry);
                let id = Id(self.next);
                self.next += 1;
                self.put(id, record)?;
                return Ok(Reply::Spawned(id));
            }
            Command::Despawn { id } => {
                self.record(*id)?;
                self.is_free(*id)?;
                self.doom(*id);
            }
            Command::Insert { id, components } => {
                let mut record = self.record(*id)?;
                self.add(&mut record, components)?;
                self.put(*id, record)?;
            }
            Command::Remove { id, components } => {
                let mut record = self.record(*id)?;
                for name in components {
                    let name = self.kinds.find(name)?.name;
                    (record.components.remove(name))
                        .ok_or_else(|| CommandError::NoComponent(name.into()))?;
                }
                self.put(*id, record)?;
            }
            Command::Set {
                id,
                component,
                path,
                value,
            } => {
                let mut record = self.record(*id)?;
                let kind = self.kinds.find(component)?;
                let now = (record.components.get_mut(kind.name))
                    .ok_or_else(|| CommandError::NoComponent(kind.name.into()))?;
                *now = kind.set(self.registry, now, path, value)?;
                self.put(*id, record)?;
            }
            Command::Animate { id, parameters } => {
                let mut record = self.record(*id)?;
                let graph = (record.components.get_mut("AnimationGraph"))
                    .ok_or_else(|| CommandError::NoComponent("AnimationGraph".into()))?;
                let given = graph["parameters"].as_object_mut().expect("normalised");
                given.extend(
                    parameters
                        .iter()
                        .map(|(name, value)| (name.clone(), json!(value))),
                );
                self.put(*id, record)?;
            }
            Command::Revert { id, components } => {
                let mut record = self.record(*id)?;
                let Some(inner) = self.inner(*id) else {
                    return Err(CommandError::BadValue(format!(
                        "entity {} is this scene's own: only one that an instance or a model brings has a file to go back to",
                        id.0
                    )));
                };
                let names = match components.is_empty() {
                    true => inner.changed(&record.components),
                    false => components.clone(),
                };
                let file = inner.components.clone();
                for name in names {
                    let name = self.kinds.find(&name)?.name;
                    match file.get(name) {
                        Some(value) => record.components.insert(name.into(), value.clone()),
                        None => record.components.remove(name),
                    };
                }
                self.put(*id, record)?;
            }
            Command::Reparent { id, parent } => {
                let mut record = self.record(*id)?;
                let mut above = *parent;
                while let Some(ancestor) = above {
                    if ancestor == *id {
                        return Err(CommandError::ParentLoop);
                    }
                    above = self.record(ancestor)?.parent;
                }
                self.is_free(*id)?;
                record.parent = *parent;
                self.put(*id, record)?;
            }
            other => {
                let json = serde_json::to_value(other).expect("commands are JSON");
                return Err(CommandError::NotAnEdit(
                    json["do"].as_str().unwrap_or("this").into(),
                ));
            }
        }
        Ok(Reply::Done)
    }
}

/// Gives a new entity what its components bring along, and a place in the world.
pub fn complete(components: &mut Components, kinds: &Authored, registry: &TypeRegistry) {
    let of = |name: &str| kinds.find(name).expect("records hold authored types");
    let given: Vec<String> = components.keys().cloned().collect();
    for (name, value) in given.iter().flat_map(|name| &of(name).brings) {
        components
            .entry(name.clone())
            .or_insert_with(|| value.clone());
    }
    let place = of("Transform");
    components
        .entry(place.name.into())
        .or_insert_with(|| place.default_json(registry));
}

/// Carries out one edit, or a batch as one, that comes from outside the game's ticks.
pub fn perform(
    world: &mut World,
    command: &Command,
    gesture: Option<Gesture>,
) -> Result<Reply, CommandError> {
    if world.resource::<Game>().mode() == Mode::Playing {
        // Between two ticks a moving entity's Transform is only what is drawn.
        crate::mode::finish_easing(world);
    }
    carry_out(world, command, gesture)
}

/// Carries out one edit, or a batch as one. While the game runs it is not history, as Stop takes it back.
pub fn carry_out(
    world: &mut World,
    command: &Command,
    gesture: Option<Gesture>,
) -> Result<Reply, CommandError> {
    let (reply, before, after) = change(world, command)?;
    record(world, before, after, gesture);
    Ok(reply)
}

/// Carries out an edit without noting it: the answer, and the entities before and after it.
pub fn change(
    world: &mut World,
    command: &Command,
) -> Result<(Reply, Records, Records), CommandError> {
    // Out of the world while the draft reads files into it.
    let mut templates = std::mem::take(&mut *world.resource_mut::<Templates>());
    let drafted = draft(world, command, &mut templates);
    world.insert_resource(templates);
    let (reply, changed, next) = drafted?;
    let before = changed.keys().map(|id| (*id, save(world, *id))).collect();
    let mut after = Records::new();
    for (id, record) in changed {
        let entity = world.resource::<Ids>().get(id);
        let inner = entity.and_then(|entity| world.get::<Inner>(entity));
        let saved = record.map(|record| match inner {
            Some(inner) if record.parent == Some(inner.parent) => inner.change(record),
            _ => Saved::Own(record),
        });
        // One that a game moves away from its instance is its own from then on.
        if let (Some(entity), Some(Saved::Own(_))) = (entity, &saved) {
            world.entity_mut(entity).remove::<Inner>();
        }
        after.insert(id, saved);
    }
    world.resource_mut::<Ids>().next = next;
    if world.resource::<Game>().mode() != Mode::Edit {
        for (id, _) in after.iter().filter(|(_, saved)| saved.is_none()) {
            // One made in this very edit was never there.
            let _ = signal::emit(world, *id, signal::REMOVED, |world| {
                json!(read(world, *id).map(|record| record.components))
            });
        }
    }
    apply(world, &after);
    Ok((reply, before, after))
}

type Drafted = (Reply, BTreeMap<Id, Option<Record>>, u64);

/// Works an edit out: the answer, the entities it changes, and the next new id.
fn draft(
    world: &World,
    command: &Command,
    templates: &mut Templates,
) -> Result<Drafted, CommandError> {
    let registry = world.resource::<AppTypeRegistry>().read();
    let mut draft = Draft {
        world,
        registry: &registry,
        kinds: world.resource::<Authored>(),
        changed: BTreeMap::new(),
        next: world.resource::<Ids>().next,
        templates,
    };
    let reply = match command {
        Command::Batch { edits } => {
            let each = edits.iter().enumerate().map(|(index, edit)| {
                draft.edit(edit).map_err(|error| CommandError::InBatch {
                    index,
                    error: Box::new(error),
                })
            });
            Reply::Batch(each.collect::<Result<_, _>>()?)
        }
        edit => draft.edit(edit)?,
    };
    Ok((reply, draft.changed, draft.next))
}

/// Notes a change of entities that is already in the world.
pub fn record(world: &mut World, before: Records, after: Records, gesture: Option<Gesture>) {
    let [before, after] = [before, after].map(|records| State {
        records,
        ..default()
    });
    note(world, before, after, gesture);
}

pub fn note(world: &mut World, before: State, after: State, gesture: Option<Gesture>) {
    let edits = world.resource::<Game>().mode() == Mode::Edit;
    let mut history = world.resource_mut::<History>();
    if edits && history.gesture != gesture {
        // Also when this edit turns out to change nothing.
        history.gesture = None;
    }
    let Some(edit) = Edit::new(before, after) else {
        return;
    };
    history.revision += 1;
    if edits {
        history.push(edit, gesture);
    }
}

pub fn undo(world: &mut World) -> Result<Reply, CommandError> {
    travel(world, |history| {
        history.done = history.done.checked_sub(1)?;
        let edit = &history.edits[history.done];
        Some((edit.after.materials.clone(), edit.before.clone()))
    })
}

pub fn redo(world: &mut World) -> Result<Reply, CommandError> {
    travel(world, |history| {
        let edit = history.edits.get(history.done)?;
        let states = (edit.before.materials.clone(), edit.after.clone());
        history.done += 1;
        Some(states)
    })
}

fn travel(
    world: &mut World,
    // What material files should hold now, and all that is to be then.
    states: fn(&mut History) -> Option<(Texts, State)>,
) -> Result<Reply, CommandError> {
    let mut history = world.resource_mut::<History>();
    let (now, then) = states(&mut history).ok_or(CommandError::NoHistory)?;
    history.gesture = None;
    history.revision += 1;
    // Before the entities name them.
    material::put(world, &now, &then.materials);
    apply(world, &then.records);
    terrain::put(world, &then.ground);
    Ok(Reply::Done)
}

/// An entity as it is in the world now.
pub fn read(world: &World, id: Id) -> Option<Record> {
    let entity = world.resource::<Ids>().get(id)?;
    let registry = world.resource::<AppTypeRegistry>().read();
    let parent = world
        .get::<ChildOf>(entity)
        .and_then(|child| world.get::<SceneId>(child.parent()));
    Some(Record {
        parent: parent.map(|id| id.0),
        components: world
            .resource::<Authored>()
            .capture(&registry, world.entity(entity)),
    })
}

/// The entities that have every component in `with` and none in `without`, lowest id first.
pub fn find(world: &World, with: &[String], without: &[String]) -> Result<Vec<Id>, CommandError> {
    let kinds = world.resource::<Authored>();
    let types = |names: &[String]| {
        let types = names.iter().map(|name| Ok(kinds.find(name)?.type_id));
        types.collect::<Result<Vec<_>, CommandError>>()
    };
    let (with, without) = (types(with)?, types(without)?);
    let ids = world.resource::<Ids>();
    let fits = |id: &Id| {
        let entity = world.entity(ids.get(*id).expect("listed"));
        with.iter().all(|with| entity.contains_type_id(*with))
            && !(without.iter()).any(|without| entity.contains_type_id(*without))
    };
    Ok(ids.all().into_iter().filter(fits).collect())
}

/// An entity as it is in the world now, as the history holds it.
pub fn save(world: &World, id: Id) -> Option<Saved> {
    let record = read(world, id)?;
    let entity = world.resource::<Ids>().get(id)?;
    Some(match world.get::<Inner>(entity) {
        Some(inner) => inner.change(record),
        None => Saved::Own(record),
    })
}

/// The whole scene as it is in the world now, as its file holds it.
pub fn read_all(world: &World) -> Records {
    let ids = world.resource::<Ids>().all();
    let mut all: Records = ids.into_iter().map(|id| (id, save(world, id))).collect();
    let parents: Vec<Id> = (all.values())
        .filter_map(|saved| match saved {
            Some(Saved::Own(record)) => record.parent,
            _ => None,
        })
        .collect();
    // One that is as in its own file is worth a line only for what was put below it.
    all.retain(|id, saved| match saved {
        Some(Saved::Changed {
            components,
            without,
            ..
        }) => !components.is_empty() || !without.is_empty() || parents.contains(id),
        _ => true,
    });
    all
}

/// Makes the entities in the world what the records say.
pub fn apply(world: &mut World, records: &Records) {
    let live = |id: Id| world.resource::<Ids>().get(id);
    let made = world.resource::<Templates>().place(
        records,
        |id| world.get::<Inner>(live(id)?).cloned(),
        |id, file| {
            let now = live(id).and_then(|entity| instance::file_at(world, entity));
            now.is_some_and(|now| now == file)
        },
    );
    let outgrown = instance::outgrown(world, records);
    realise(world, records, &made, outgrown);
}

/// Puts what was worked out from the records into the world, and takes out what is outgrown.
pub fn realise(
    world: &mut World,
    records: &Records,
    made: &BTreeMap<Id, Placed>,
    outgrown: Vec<Entity>,
) {
    let registry = world.resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    world.resource_scope(|world, kinds: Mut<Authored>| {
        for (id, Placed { inner, .. }) in made {
            let entity = match world.resource::<Ids>().get(*id) {
                Some(entity) => entity,
                None => world.spawn(SceneId(*id)).id(),
            };
            if let Some(inner) = inner {
                world.entity_mut(entity).insert(inner.clone());
            }
        }
        // Now that every parent exists.
        for (id, Placed { record, .. }) in made {
            let ids = world.resource::<Ids>();
            let entity = ids.get(*id).expect("made above");
            // An undone edit may be of one below an entity that is gone from its instance's file since.
            let parent = record.parent.and_then(|parent| ids.get(parent));
            if world.get::<ChildOf>(entity).map(ChildOf::parent) != parent {
                match parent {
                    Some(parent) => world.entity_mut(entity).insert(ChildOf(parent)),
                    None => world.entity_mut(entity).remove::<ChildOf>(),
                };
            }
        }
        // The places of all come first: a new body takes its own from them, for the rays cast before the next tick.
        let place = kinds.find("Transform").expect("authored").name;
        for (id, record, places) in [true, false].into_iter().flat_map(|places| {
            made.iter()
                .map(move |(id, made)| (id, &made.record, places))
        }) {
            let entity = world.resource::<Ids>().get(*id).expect("made above");
            let mut entity = world.entity_mut(entity);
            let values = record.components.iter();
            for (name, value) in values.filter(|(name, _)| (*name == place) == places) {
                let kind = kinds.find(name).expect("records hold authored types");
                if kind.capture(&registry, (&entity).into()).as_ref() != Some(value) {
                    let value = kind
                        .read(&registry, value)
                        .expect("records hold checked values");
                    component_of(&registry, kind.type_id).insert(
                        &mut entity,
                        value.as_partial_reflect(),
                        &registry,
                    );
                }
            }
            if places {
                continue;
            }
            // Also what Bevy added along with the others, if it had been taken off.
            for kind in kinds.kinds() {
                if !record.components.contains_key(kind.name) {
                    component_of(&registry, kind.type_id).remove(&mut entity);
                }
            }
        }
    });
    // Last, so that a child that moved away from a deleted parent lives. An instance's new file may have an entity of the
    // same id as one that goes with the old.
    let gone = (records.iter()).filter(|(id, saved)| saved.is_none() && !made.contains_key(id));
    let gone: Vec<Entity> = gone
        .filter_map(|(id, _)| world.resource::<Ids>().get(*id))
        .collect();
    for entity in gone.into_iter().chain(outgrown) {
        if let Ok(entity) = world.get_entity_mut(entity) {
            entity.despawn();
        }
    }
    world.flush();
    world.resource_scope(|world, mut selection: Mut<Selection>| {
        selection
            .0
            .retain(|id| world.resource::<Ids>().get(*id).is_some());
    });
}

/// Makes the scene exactly these records, from new entities: nothing of the old ones' derived state lives on.
pub fn replace_all(world: &mut World, records: &Records) {
    let selected = world.resource::<Selection>().0.clone();
    let old = world.resource::<Ids>().all();
    apply(world, &old.into_iter().map(|id| (id, None)).collect());
    world.resource_mut::<Selection>().0 = selected;
    apply(world, records);
    world.resource_mut::<History>().revision += 1;
}

/// An entity as a reply shows it, with the values of the components that `wanted` lets through.
pub fn show(world: &World, id: Id, record: Record, wanted: impl Fn(&str) -> bool) -> Shown {
    let inner = (world.resource::<Ids>().get(id)).and_then(|entity| world.get::<Inner>(entity));
    let mut components = record.components;
    let changed = inner.map_or(Vec::new(), |inner| inner.changed(&components));
    let name = components
        .get("Name")
        .and_then(Value::as_str)
        .map(str::to_owned);
    components.retain(|name, _| wanted(name));
    Shown {
        id,
        parent: record.parent,
        name,
        components,
        changed,
    }
}
