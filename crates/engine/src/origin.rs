//! Large coordinates: the engine's own zero moves along with whoever looks, so that a place near to them is a small number,
//! exact in 32 bits, in the picture and in the physics. Nobody outside sees it: records, commands and scripts have places in
//! the world, and what goes in or out of the engine is moved here.
//!
//! It moves in steps, seldom, and by numbers that take nothing from those they are added to. What stands in a cell stays as it
//! is, as only the entities that are below no other move.

use avian3d::collider_tree::ColliderTrees;
use avian3d::collision::collider::EnlargedAabb;
use avian3d::prelude::{ColliderAabb, Position};
use bevy::gizmos::transform_gizmo::TransformGizmoState;
use bevy::math::{DAffine3, DVec3};
use bevy::prelude::*;
use locus_protocol::Components;
use serde_json::{Value, json};

use crate::author::shorten;
use crate::character::Stance;
use crate::edit::History;
use crate::feet::Footing;
use crate::follow::Orbit;
use crate::ids::SceneId;
use crate::{brush, cloth, effect, jiggle, mode, ragdoll, shape, sound};

/// Where in the world the engine's zero is, in whole steps.
#[derive(Resource, Default)]
pub struct Origin(pub Vec3);

/// Half a step is as far as a picture's numbers are good to a quarter of a millimetre.
const STEP: f32 = 1024.0;
/// So far from the origin it moves. More than a step, or it would go to and fro.
const FAR: f32 = 2048.0;

/// Where an entity was put in the world, as long as it stays there: what was once added up would not come apart again.
#[derive(Component, Clone, Copy)]
struct Stood {
    world: DVec3,
    here: Vec3,
}

/// Where one that is below no other is in the world.
fn in_world(world: &World, entity: Entity) -> Option<DVec3> {
    let here = world.get::<Transform>(entity)?.translation;
    let stood = world.get::<Stood>(entity);
    Some(match stood.filter(|stood| stood.here == here) {
        Some(stood) => stood.world,
        None => here.as_dvec3() + world.resource::<Origin>().0.as_dvec3(),
    })
}

/// Where an entity is in the world, by the Transforms as they are now. It is the same to the last digit wherever the origin
/// is.
pub fn true_place(world: &World, entity: Entity) -> DAffine3 {
    let mut place = DAffine3::IDENTITY;
    let mut above = Some(entity);
    while let Some(entity) = above {
        above = world.get::<ChildOf>(entity).map(ChildOf::parent);
        if let Some(transform) = world.get::<Transform>(entity) {
            let at = match above {
                Some(_) => transform.translation.as_dvec3(),
                None => in_world(world, entity).expect("it has a Transform"),
            };
            let (scale, turn) = (transform.scale.as_dvec3(), transform.rotation.as_dquat());
            place = DAffine3::from_scale_rotation_translation(scale, turn, at) * place;
        }
    }
    place
}

/// Keeps where an entity was put, which the origin may be too far from to say.
pub fn stand(world: &mut World, entity: Entity, components: &Components) {
    if world.resource::<Origin>().0 != Vec3::ZERO
        && is_top(world, entity)
        && let Some(place) = shape::translation(components)
        && in_world(world, entity).map(|at| at.as_vec3()) != Some(place)
        && let Some(transform) = world.get::<Transform>(entity)
    {
        let stood = Stood {
            world: place.as_dvec3(),
            here: transform.translation,
        };
        world.entity_mut(entity).insert(stood);
    }
}

/// Moves the origin near to a place, given from where it is now, if that has become far.
pub fn follow(world: &mut World, at: Vec3) {
    let far = at.with_y(0.0);
    let is_held = world.resource::<TransformGizmoState>().active || brush::waits(world);
    if far.abs().max_element() > FAR && far.is_finite() && !is_held {
        let to = world.resource::<Origin>().0 + (far / STEP).round() * STEP;
        shift(world, to);
    }
}

pub fn shift(world: &mut World, to: Vec3) {
    let by = world.resource::<Origin>().0 - to;
    if by == Vec3::ZERO {
        return;
    }
    // Between two ticks a moving entity is where it is drawn.
    mode::finish_easing(world);
    let mut tops =
        world.query_filtered::<(Entity, Has<SceneId>), (With<Transform>, Without<ChildOf>)>();
    let tops: Vec<(Entity, bool)> = tops.iter(world).collect();
    for (entity, is_scene) in tops {
        let stood = in_world(world, entity).expect("asked for");
        let mut transform = world.get_mut::<Transform>(entity).expect("asked for");
        let here = match is_scene {
            true => (stood - to.as_dvec3()).as_vec3(),
            false => transform.translation + by,
        };
        transform.translation = here;
        if is_scene {
            let stood = Stood { world: stood, here };
            world.entity_mut(entity).insert(stood);
        }
    }
    world.insert_resource(Origin(to));

    // What Bevy and Avian would work out late in this frame or in the next tick, and commands and scripts ask for before.
    for mut place in world.query::<&mut GlobalTransform>().iter_mut(world) {
        let mut affine = place.affine();
        affine.translation += Vec3A::from(by);
        *place = affine.into();
    }
    for mut place in world.query::<&mut Position>().iter_mut(world) {
        place.0 += by;
    }
    let mut boxes = world.query::<(&mut ColliderAabb, &mut EnlargedAabb)>();
    for (mut tight, mut wide) in boxes.iter_mut(world) {
        let moved = |aabb: ColliderAabb| ColliderAabb::from_min_max(aabb.min + by, aabb.max + by);
        *tight = moved(*tight);
        *wide = EnlargedAabb::new(moved(wide.get()));
    }
    for tree in world.resource_mut::<ColliderTrees>().iter_trees_mut() {
        for node in &mut tree.bvh.nodes {
            node.aabb.min += Vec3A::from(by);
            node.aabb.max += Vec3A::from(by);
        }
    }
    let mut with_places =
        world.query_filtered::<Entity, Or<(With<Stance>, With<Orbit>, With<Footing>)>>();
    let with_places: Vec<Entity> = with_places.iter(world).collect();
    for entity in with_places {
        move_places(world, entity, by);
    }
    ragdoll::move_by(world, by);
    jiggle::move_by(world, by);
    cloth::move_by(world, by);
    effect::move_by(world, by);
    sound::move_by(world, by);
    world.resource_mut::<History>().revision += 1;
}

/// Moves the places in the world that components of an entity hold, but for its own.
fn move_places(world: &mut World, entity: Entity, by: Vec3) {
    if let Some(mut stance) = world.get_mut::<Stance>(entity)
        && let Some(ground) = &mut stance.ground
    {
        ground.point += by;
    }
    if let Some(mut orbit) = world.get_mut::<Orbit>(entity)
        && let Some(at) = &mut orbit.at
    {
        *at += by;
    }
    if let Some(mut footing) = world.get_mut::<Footing>(entity) {
        for foot in &mut footing.feet {
            foot.place += by.xz();
        }
    }
}

/// For an entity just made from a record that is below another.
pub fn came_in(world: &mut World, entity: Entity) {
    let origin = world.resource::<Origin>().0;
    if origin != Vec3::ZERO {
        move_places(world, entity, -origin);
    }
}

/// The same in a record of one component; the entity's own place not among them.
fn move_json(name: &str, value: &mut Value, by: Vec3) {
    let by = by.to_array();
    let add = |place: &mut Value, along: &[usize]| {
        for (number, along) in place.as_array_mut().into_iter().flatten().zip(along) {
            let moved = number.as_f64().unwrap_or_default() as f32 + by[*along];
            *number = shorten(json!(moved));
        }
    };
    match name {
        // By pointers, as to index one that is null would put something in.
        "Stance" => {
            (value.pointer_mut("/ground/point").into_iter()).for_each(|at| add(at, &[0, 1, 2]))
        }
        "Orbit" => (value.pointer_mut("/at").into_iter()).for_each(|at| add(at, &[0, 1, 2])),
        "Footing" => {
            let feet = value.pointer_mut("/feet").and_then(Value::as_array_mut);
            let places = feet.into_iter().flatten();
            let places = places.filter_map(|foot| foot.pointer_mut("/place"));
            places.for_each(|at| add(at, &[0, 2]));
        }
        _ => {}
    }
}

/// Whether an entity's Transform is its place in the world.
fn is_top(world: &World, entity: Entity) -> bool {
    world.get::<ChildOf>(entity).is_none()
}

/// What was read of an entity, as the world outside has it.
pub fn out(world: &World, entity: Entity, components: &mut Components) {
    let origin = world.resource::<Origin>().0;
    if origin == Vec3::ZERO {
        return;
    }
    for (name, value) in components.iter_mut() {
        move_json(name, value, origin);
    }
    if is_top(world, entity)
        && let Some(place) = in_world(world, entity)
    {
        shape::put_translation(components, place.as_vec3());
    }
}

/// The other way: a component of an entity, as all who are not the engine see it.
pub fn seen(world: &World, entity: Entity, name: &str, value: Value) -> Value {
    let mut one = Components::from([(name.to_owned(), value)]);
    out(world, entity, &mut one);
    one.remove(name).expect("just put in")
}

/// Where the Transform of an entity counts from, seen from the engine's zero.
pub fn zero(world: &World, entity: Entity) -> Vec3 {
    match is_top(world, entity) {
        true => world.resource::<Origin>().0,
        false => Vec3::ZERO,
    }
}

/// A component of a record, as the engine has it for this entity. Where it is as `out` gave it, it is as it was.
pub fn given(world: &World, entity: Entity, name: &str, value: &Value) -> Value {
    let origin = world.resource::<Origin>().0;
    let mut one = Components::from([(name.to_owned(), value.clone())]);
    if origin != Vec3::ZERO {
        for (name, value) in &mut one {
            move_json(name, value, -origin);
        }
        if is_top(world, entity)
            && let Some(place) = shape::translation(&one)
        {
            let here = (world.get::<Transform>(entity))
                .filter(|_| in_world(world, entity).map(|at| at.as_vec3()) == Some(place))
                .map_or(place - origin, |transform| transform.translation);
            shape::put_translation(&mut one, here);
        }
    }
    one.remove(name).expect("just put in")
}
