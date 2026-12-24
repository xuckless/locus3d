//! Lasting ids: the component that carries one, and the index from id to Bevy entity.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use locus_protocol::Id;

use crate::bones::Found;
use crate::ragdoll::Limb;

/// Marks an entity of the scene. Entities without one (a glTF's parts, the editor's camera) are derived or the engine's
/// own, and no command sees them.
#[derive(Component, Clone, Copy, Debug)]
#[component(immutable, on_insert = enter, on_discard = leave)]
pub struct SceneId(pub Id);

#[derive(Resource, Default)]
pub struct Ids {
    entities: HashMap<Id, Found>,
    /// Only grows while the engine runs, so an id never comes back for another entity.
    pub next: u64,
}

impl Ids {
    pub fn get(&self, id: Id) -> Option<Found> {
        self.entities.get(&id).copied()
    }

    /// For all that a folded bone (`bones`) can't have or be.
    pub fn whole(&self, id: Id) -> Option<Entity> {
        self.get(id)?.whole()
    }

    /// For a bone whose entity has just gone.
    pub fn fold(&mut self, id: Id, bone: Found) {
        self.entities.insert(id, bone);
    }

    /// For bones that go while they are folded.
    pub fn unfold(&mut self, ids: &[Id]) {
        for id in ids {
            self.entities.remove(id);
        }
    }

    /// Every id of the scene, lowest first.
    pub fn all(&self) -> Vec<Id> {
        let mut all: Vec<Id> = self.entities.keys().copied().collect();
        all.sort_unstable();
        all
    }
}

fn enter(mut world: DeferredWorld, context: HookContext) {
    let id = world
        .get::<SceneId>(context.entity)
        .expect("just inserted")
        .0;
    let mut ids = world.resource_mut::<Ids>();
    ids.entities.insert(id, context.entity.into());
    if !id.is_inner() {
        ids.next = ids.next.max(id.0 + 1);
    }
}

fn leave(mut world: DeferredWorld, context: HookContext) {
    let id = world.get::<SceneId>(context.entity).expect("still there").0;
    world.resource_mut::<Ids>().entities.remove(&id);
}

/// The scene entity that `entity` is or is a part of, for example of a glTF's mesh. The body of a ragdoll's bone is that bone.
pub fn owner(world: &World, mut entity: Entity) -> Option<Id> {
    loop {
        if let Some(id) = world.get::<SceneId>(entity) {
            return Some(id.0);
        }
        entity = match world.get::<Limb>(entity) {
            Some(limb) => limb.bone,
            None => world.get::<ChildOf>(entity)?.parent(),
        };
    }
}
