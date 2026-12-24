//! A pose to look at while the scene is being edited. It is on the model only from late in a frame, when all that is asked
//! and changed in it is done, until the next frame begins: no command, snapshot or file can ever hold it.

use std::collections::BTreeSet;

use bevy::mesh::morph::MorphWeights;
use bevy::prelude::*;
use locus_protocol::{CommandError, Id, Mode};

use super::{put, put_weights};
use crate::ids::Ids;
use crate::instance::{self, Templates};
use crate::mode::Game;
use crate::{gizmo, graph, model};

#[derive(Resource, Default)]
pub struct Posed {
    shown: Option<Shown>,
    /// The nodes as they were before, with the weights of their shapes, while the pose is on them.
    before: Vec<(Entity, Transform, Option<MorphWeights>)>,
    /// Grows with every other pose.
    pub changes: u64,
}

struct Shown {
    model: Id,
    animation: String,
    seconds: f32,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Posed>()
        .add_systems(First, take_off)
        .add_systems(
            PostUpdate,
            // The gizmo moves entities from where they stand in the scene.
            put_on
                .after(gizmo::follow)
                .before(TransformSystems::Propagate),
        );
}

pub fn show(
    world: &mut World,
    model: Id,
    animation: Option<String>,
    seconds: f32,
) -> Result<(), CommandError> {
    let known = instance::animations(world, model)?;
    if let Some(animation) = &animation {
        let known = known.iter().map(|animation| animation.name.as_str());
        graph::known("animation", animation, known).map_err(CommandError::BadValue)?;
    }
    let mut posed = world.resource_mut::<Posed>();
    posed.changes += 1;
    posed.shown = animation.map(|animation| Shown {
        model,
        animation,
        seconds,
    });
    Ok(())
}

pub fn put_on(world: &mut World) {
    let editing = world.resource::<Game>().mode() == Mode::Edit;
    let shown = world.resource_mut::<Posed>().shown.take();
    let Some(shown) = shown.filter(|_| editing) else {
        return;
    };
    // The entity, its model or the animation may be gone since.
    let Some(entity) = world.resource::<Ids>().whole(shown.model) else {
        return;
    };
    let file = instance::file_at(world, entity).unwrap_or_default();
    let clips = world.resource::<Templates>().clips(&file);
    let mut clips = clips.unwrap_or_default().iter();
    let Some(clip) = clips.find(|clip| clip.about.name == shown.animation) else {
        return;
    };
    let clip = clip.clone();
    let nodes = model::live_nodes(world, shown.model, entity);
    let moved: BTreeSet<Id> = clip.tracks.iter().map(|track| track.node).collect();
    let before = (moved.iter().filter_map(|node| nodes.get(node)?.whole()))
        .filter_map(|node| Some((node, *world.get(node)?, world.get(node).cloned())))
        .collect();
    for track in &clip.tracks {
        if let Some(node) = nodes.get(&track.node).and_then(|node| node.whole()) {
            let value = track.at(shown.seconds);
            put_weights(world, node, &value);
            if let Some(mut place) = world.get_mut::<Transform>(node) {
                put(&mut place, track.property, &value);
            }
        }
    }
    let mut posed = world.resource_mut::<Posed>();
    posed.shown = Some(shown);
    posed.before = before;
}

fn take_off(world: &mut World) {
    for (node, place, weights) in std::mem::take(&mut world.resource_mut::<Posed>().before) {
        let Ok(mut node) = world.get_entity_mut(node) else {
            continue;
        };
        if let Some(mut now) = node.get_mut::<Transform>() {
            now.set_if_neq(place);
        }
        if let (Some(mut now), Some(weights)) = (node.get_mut::<MorphWeights>(), weights) {
            *now = weights;
        }
    }
}
