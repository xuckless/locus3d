//! The bones of a model as one: a figure of 400 bones has one component with the places of all of them, which its skins are
//! drawn from.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::gltf::gltf;
use bevy::math::Affine3A;
use bevy::prelude::*;
use locus_protocol::Id;

/// The bones of a model's file, those above first.
pub struct Skeleton {
    /// Their ids in the file.
    keys: Vec<Id>,
    at: HashMap<Id, usize>,
}

impl Skeleton {
    /// Of the nodes in `keys`, each after the one above it, those that a skin of the file names. None without a skin.
    pub fn read(gltf: &gltf::Gltf, nodes: impl Iterator<Item = (usize, Id)>) -> Option<Arc<Self>> {
        let mut is_bone = vec![false; gltf.nodes().len()];
        for bone in gltf.skins().flat_map(|skin| skin.joints()) {
            is_bone[bone.index()] = true;
        }
        let keys: Vec<Id> = nodes
            .filter(|(node, _)| is_bone[*node])
            .map(|(_, key)| key)
            .collect();
        let at = keys.iter().enumerate().map(|(at, key)| (*key, at));
        let at = at.collect();
        (!keys.is_empty()).then(|| Arc::new(Self { keys, at }))
    }

    /// The place of a bone among them, by its id in the file.
    pub fn at(&self, key: Id) -> Option<usize> {
        self.at.get(&key).copied()
    }
}

/// On an entity with a `Model` that has a skin.
#[derive(Component)]
pub struct Bones {
    pub skeleton: Arc<Skeleton>,
    /// None: the game took it away.
    entities: Vec<Option<Entity>>,
    /// Where each is in the world as it is seen in this frame. One that is taken away stays where it was.
    pub seen: Vec<Affine3A>,
}

impl Bones {
    pub fn new(skeleton: Arc<Skeleton>, entity: impl Fn(Id) -> Option<Entity>) -> Self {
        Self {
            entities: skeleton.keys.iter().map(|key| entity(*key)).collect(),
            seen: vec![Affine3A::IDENTITY; skeleton.keys.len()],
            skeleton,
        }
    }
}

pub fn plugin(app: &mut App) {
    app.add_systems(PostUpdate, see.after(TransformSystems::Propagate));
}

fn see(mut figures: Query<&mut Bones>, places: Query<&GlobalTransform>) {
    figures.par_iter_mut().for_each(|mut bones| {
        let Bones { entities, seen, .. } = &mut *bones;
        for (entity, seen) in entities.iter().zip(seen) {
            if let Some(place) = entity.and_then(|entity| places.get(entity).ok()) {
                *seen = place.affine();
            }
        }
    });
}
