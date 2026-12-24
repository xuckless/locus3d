//! The handles for moving, turning and scaling the selected entities: Bevy's own transform gizmo, held by a grip of ours.
//! Bevy's moves one entity without a parent; the grip is that entity, and its motion goes to all selected ones.

use std::collections::BTreeSet;

use bevy::gizmos::transform_gizmo::{
    TransformGizmoFocus, TransformGizmoMode, TransformGizmoPlugin, TransformGizmoSettings,
    TransformGizmoState, TransformGizmoSystems,
};
use bevy::prelude::*;
use locus_protocol::{Id, Tool};

use crate::cameras;
use crate::edit::{self, History, Records};
use crate::execute::Using;
use crate::ids::{Ids, owner};
use crate::instance::Inner;
use crate::kit::{self, Stepping};
use crate::look::Selection;
use crate::timeline;

#[derive(Component)]
struct Grip;

/// An entity under the grip, as it was when the drag began.
struct Held {
    id: Id,
    /// Where it is in the scene, if that is covered by a moment of a timeline.
    covered: Option<Transform>,
    local: Transform,
    parent: GlobalTransform,
}

/// One drag is one edit, noted when it ends.
#[derive(Resource, Default)]
enum Drag {
    #[default]
    Idle,
    Moving {
        grip: Transform,
        held: Vec<Held>,
        before: Records,
    },
    /// A command ended it. What the hand still does until it lets go moves nothing.
    Cut,
}

pub fn plugin(app: &mut App) {
    app.add_plugins(TransformGizmoPlugin)
        .init_resource::<Drag>()
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn((Grip, Transform::default()));
        })
        .add_systems(
            PostUpdate,
            follow
                .before(TransformGizmoSystems)
                .before(TransformSystems::Propagate),
        );
}

/// Whether a drag moves it now.
pub fn holds(world: &World, id: Id) -> bool {
    match world.resource::<Drag>() {
        Drag::Moving { held, .. } => held.iter().any(|held| held.id == id),
        Drag::Idle | Drag::Cut => false,
    }
}

/// Whether a press now would take a handle.
pub fn is_under_pointer(world: &World) -> bool {
    world
        .resource::<TransformGizmoState>()
        .hovered_axis
        .is_some()
}

pub fn follow(world: &mut World) {
    let active = world.resource::<TransformGizmoState>().active;
    let Ok(grip) = world.query_filtered::<Entity, With<Grip>>().single(world) else {
        return;
    };
    match (std::mem::take(&mut *world.resource_mut::<Drag>()), active) {
        (Drag::Idle | Drag::Cut, false) => place(world, grip),
        (Drag::Idle, true) => {
            let drag = begin(world, grip);
            world.insert_resource(drag);
        }
        (Drag::Cut, true) => world.insert_resource(Drag::Cut),
        (moving @ Drag::Moving { .. }, active) => {
            carry(world, grip, &moving);
            match active {
                true => world.insert_resource(moving),
                false => note(world, moving),
            }
        }
    }
}

/// Ends a drag for a command that changes the scene, so that the drag is in the history before it.
pub fn let_go(world: &mut World) {
    let moving = std::mem::take(&mut *world.resource_mut::<Drag>());
    if matches!(moving, Drag::Idle) {
        return;
    }
    note(world, moving);
    world.insert_resource(Drag::Cut);
}

fn note(world: &mut World, drag: Drag) {
    if let Drag::Moving { held, before, .. } = drag {
        for held in &held {
            let entity = world.resource::<Ids>().whole(held.id);
            let Some((entity, was)) = entity.zip(held.covered) else {
                continue;
            };
            let to = std::mem::replace(
                &mut *world.get_mut::<Transform>(entity).expect("it was moved"),
                was,
            );
            timeline::take(world, entity, to);
        }
        let after = before
            .keys()
            .map(|id| (*id, edit::save(world, *id)))
            .collect();
        edit::record(world, before, after, None);
    }
}

/// The selected entities that no other selected one carries along.
fn outermost(world: &World) -> Vec<Id> {
    let chosen = &world.resource::<Selection>().0;
    let ids = world.resource::<Ids>();
    let carried = |id: &Id| {
        let mut above = ids
            .whole(*id)
            .and_then(|entity| world.get::<ChildOf>(entity));
        while let Some(parent) = above.map(ChildOf::parent) {
            if owner(world, parent).is_some_and(|id| chosen.contains(&id)) {
                return true;
            }
            above = world.get::<ChildOf>(parent);
        }
        false
    };
    chosen.iter().filter(|id| !carried(id)).copied().collect()
}

/// Whether a node of a model is chosen.
fn is_node(world: &World) -> bool {
    let first = world.resource::<Selection>().0.first();
    let entity = first.and_then(|id| world.resource::<Ids>().whole(*id));
    let inner = entity.and_then(|entity| world.get::<Inner>(entity));
    inner.is_some_and(|inner| inner.node.is_some())
}

/// Puts the grip on what is selected, or away.
fn place(world: &mut World, grip: Entity) {
    let mode = match world.resource::<Using>().0 {
        Tool::Select | Tool::Sculpt => None,
        Tool::Move => Some(TransformGizmoMode::Translate),
        Tool::Rotate => Some(TransformGizmoMode::Rotate),
        Tool::Scale => Some(TransformGizmoMode::Scale),
        Tool::Pose => is_node(world).then_some(TransformGizmoMode::Rotate),
    };
    let in_view = cameras::eye_in_use(world).is_some();
    let ids = world.resource::<Ids>();
    let places: Vec<Transform> = (outermost(world).into_iter())
        .filter_map(|id| world.get::<GlobalTransform>(ids.whole(id)?))
        .map(GlobalTransform::compute_transform)
        .collect();
    let (Some(mode), Some(first), true) = (mode, places.first(), in_view) else {
        world.entity_mut(grip).remove::<TransformGizmoFocus>();
        return;
    };
    let middle = places.iter().map(|place| place.translation).sum::<Vec3>() / places.len() as f32;
    let place = Transform::from_translation(middle).with_rotation(first.rotation);
    let steps = world.resource::<Stepping>().0;
    let step = |size: f32| (size > 0.0).then_some(size);
    let mut settings = world.resource_mut::<TransformGizmoSettings>();
    settings.mode = mode;
    settings.snap_translate = step(steps.metres);
    settings.snap_rotate = step(steps.degrees.to_radians());
    settings.snap_scale = step(steps.scale);
    world.entity_mut(grip).insert((place, TransformGizmoFocus));
}

fn begin(world: &mut World, grip: Entity) -> Drag {
    let ids = world.resource::<Ids>();
    let mut shown_by = BTreeSet::new();
    let hold = |id: Id| {
        let live = ids.whole(id)?;
        let entity = world.entity(live);
        let was = *entity.get()?;
        let shown = timeline::place(world, live);
        shown_by.extend(shown.map(|(timeline, _)| timeline));
        let parent = entity
            .get::<ChildOf>()
            .and_then(|child| world.get::<GlobalTransform>(child.parent()));
        Some(Held {
            id,
            covered: shown.is_some().then_some(was),
            local: shown.map_or(was, |(_, place)| place),
            parent: parent.copied().unwrap_or_default(),
        })
    };
    let held: Vec<Held> = outermost(world).into_iter().filter_map(hold).collect();
    Drag::Moving {
        // The gizmo moves it only from the next frame on.
        grip: world.get::<Transform>(grip).copied().unwrap_or_default(),
        before: (held.iter().map(|held| held.id).chain(shown_by))
            .map(|id| (id, edit::save(world, id)))
            .collect(),
        held,
    }
}

/// Moves the held entities as far as the grip has moved since the drag began.
fn carry(world: &mut World, grip: Entity, drag: &Drag) {
    let Drag::Moving {
        grip: start, held, ..
    } = drag
    else {
        return;
    };
    let now = *world.get::<Transform>(grip).expect("the grip has a place");
    let turn = now.rotation * start.rotation.inverse();
    for Held {
        id, local, parent, ..
    } in held
    {
        let old = parent.mul_transform(*local);
        let place = now.translation + turn * (old.translation() - start.translation);
        let (_, parent_rotation, _) = parent.to_scale_rotation_translation();
        let turn = parent_rotation.inverse() * turn * parent_rotation;
        let new = Transform {
            translation: parent.affine().inverse().transform_point3(place),
            rotation: (turn * local.rotation).normalize(),
            scale: local.scale * now.scale / start.scale,
        };
        let entity = world.resource::<Ids>().whole(*id);
        let transform = entity.and_then(|entity| world.get_mut::<Transform>(entity));
        if let Some(mut transform) = transform
            && now != *start
            && *transform != new
        {
            *transform = new;
            world.resource_mut::<History>().revision += 1;
        }
    }
    if world.resource::<Using>().0 == Tool::Move && now != *start {
        let held: Vec<Id> = held.iter().map(|held| held.id).collect();
        kit::jump(world, &held);
    }
}
