//! Edits of the scene, as data. An edit is worked out on records of the entities it touches; only when all of it is right
//! are the new records put into the world. Undo, redo, stop and open put records into the world the same way.

use std::collections::BTreeMap;

use bevy::prelude::*;
use bevy::reflect::TypeRegistry;
use locus_protocol::{Command, CommandError, Components, Entity as Shown, Id, Mode, Reply};
use serde_json::Value;

use crate::author::{Authored, component_of};
use crate::ids::{Ids, SceneId};
use crate::look::Selection;
use crate::mode::Game;

/// An entity as people and agents made it.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub parent: Option<Id>,
    pub components: Components,
}

/// Entities by id; `None` for one that is not there.
pub type Records = BTreeMap<Id, Option<Record>>;

struct Edit {
    before: Records,
    after: Records,
}

impl Edit {
    /// `None` if nothing changed.
    fn new(before: Records, mut after: Records) -> Option<Self> {
        // Made and unmade within one edit.
        after.retain(|id, record| record.is_some() || before[id].is_some());
        let before: Records = before
            .into_iter()
            .filter(|(id, _)| after.contains_key(id))
            .collect();
        (before != after).then_some(Self { before, after })
    }

    /// Both as one.
    fn then(mut self, next: Self) -> Option<Self> {
        for (id, record) in next.before {
            self.before.entry(id).or_insert(record);
        }
        self.after.extend(next.after);
        Self::new(self.before, self.after)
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
        self.saved != Some(self.done)
    }

    pub fn can_undo(&self) -> bool {
        self.done > 0
    }

    pub fn can_redo(&self) -> bool {
        self.done < self.edits.len()
    }

    fn push(&mut self, edit: Edit, gesture: Option<Gesture>) {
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
    changed: Records,
    next: u64,
}

impl Draft<'_> {
    fn record(&self, id: Id) -> Result<Record, CommandError> {
        let changed = self.changed.get(&id).cloned();
        changed
            .unwrap_or_else(|| read(self.world, id))
            .ok_or(CommandError::NoEntity(id))
    }

    fn put(&mut self, id: Id, record: Record) {
        self.changed.insert(id, Some(record));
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
                self.put(id, record);
                return Ok(Reply::Spawned(id));
            }
            Command::Despawn { id } => {
                self.record(*id)?;
                let mut doomed = vec![*id];
                while let Some(id) = doomed.pop() {
                    doomed.extend(self.children(id));
                    self.changed.insert(id, None);
                }
            }
            Command::Insert { id, components } => {
                let mut record = self.record(*id)?;
                self.add(&mut record, components)?;
                self.put(*id, record);
            }
            Command::Remove { id, components } => {
                let mut record = self.record(*id)?;
                for name in components {
                    let name = self.kinds.find(name)?.name;
                    (record.components.remove(name))
                        .ok_or_else(|| CommandError::NoComponent(name.into()))?;
                }
                self.put(*id, record);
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
                self.put(*id, record);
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
                record.parent = *parent;
                self.put(*id, record);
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
    let registry = world.resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    let mut draft = Draft {
        world,
        registry: &registry,
        kinds: world.resource::<Authored>(),
        changed: Records::new(),
        next: world.resource::<Ids>().next,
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
    let (after, next) = (draft.changed, draft.next);
    let before = after.keys().map(|id| (*id, read(world, *id))).collect();
    drop(registry);
    world.resource_mut::<Ids>().next = next;
    apply(world, &after);
    record(world, before, after, gesture);
    Ok(reply)
}

/// Notes a change that is already in the world.
pub fn record(world: &mut World, before: Records, after: Records, gesture: Option<Gesture>) {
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
        Some(history.edits[history.done].before.clone())
    })
}

pub fn redo(world: &mut World) -> Result<Reply, CommandError> {
    travel(world, |history| {
        let records = history.edits.get(history.done)?.after.clone();
        history.done += 1;
        Some(records)
    })
}

fn travel(
    world: &mut World,
    records: fn(&mut History) -> Option<Records>,
) -> Result<Reply, CommandError> {
    let mut history = world.resource_mut::<History>();
    let records = records(&mut history).ok_or(CommandError::NoHistory)?;
    history.gesture = None;
    history.revision += 1;
    apply(world, &records);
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

/// The whole scene as it is in the world now.
pub fn read_all(world: &World) -> Records {
    let ids = world.resource::<Ids>().all();
    ids.into_iter().map(|id| (id, read(world, id))).collect()
}

/// Makes the entities in the world what the records say.
pub fn apply(world: &mut World, records: &Records) {
    let registry = world.resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    world.resource_scope(|world, kinds: Mut<Authored>| {
        let made: Vec<_> = (records.iter())
            .filter_map(|(id, record)| Some((*id, record.as_ref()?)))
            .collect();
        for (id, _) in &made {
            if world.resource::<Ids>().get(*id).is_none() {
                world.spawn(SceneId(*id));
            }
        }
        // Now that every parent exists.
        for (id, record) in &made {
            let ids = world.resource::<Ids>();
            let entity = ids.get(*id).expect("made above");
            let parent = record
                .parent
                .map(|parent| ids.get(parent).expect("records are whole"));
            if world.get::<ChildOf>(entity).map(ChildOf::parent) != parent {
                match parent {
                    Some(parent) => world.entity_mut(entity).insert(ChildOf(parent)),
                    None => world.entity_mut(entity).remove::<ChildOf>(),
                };
            }
        }
        // The places of all come first: a new body takes its own from them, for the rays cast before the next tick.
        let place = kinds.find("Transform").expect("authored").name;
        for (id, record, places) in [true, false]
            .into_iter()
            .flat_map(|places| made.iter().map(move |(id, record)| (id, record, places)))
        {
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
    // Last, so that a child that moved away from a deleted parent lives.
    for (id, _) in records.iter().filter(|(_, record)| record.is_none()) {
        if let Some(entity) = world.resource::<Ids>().get(*id) {
            world.despawn(entity);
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
pub fn show(id: Id, record: Record, wanted: impl Fn(&str) -> bool) -> Shown {
    let mut components = record.components;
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
    }
}
