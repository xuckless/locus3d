//! Puts what is solid where it is, before each step of the physics. Avian would do so for all that is in the world, which
//! with many characters is mostly bones that no body cares for.

use avian3d::physics_transform::{PhysicsTransformConfig, PhysicsTransformSystems, Position};
use bevy::ecs::entity::EntityHashSet;
use bevy::prelude::*;
use bevy::transform::systems::sync_simple_transforms;

pub fn plugin(app: &mut App) {
    (app.world_mut().resource_mut::<PhysicsTransformConfig>()).propagate_before_physics = false;
    app.add_systems(
        FixedPostUpdate,
        (sync_simple_transforms, place)
            .chain()
            .in_set(PhysicsTransformSystems::Propagate),
    );
}

/// What hangs on something, or has something hang on it.
type Linked = Or<(With<ChildOf>, With<Children>)>;

/// Those that hang on something or on which something hangs, and all that is above them, from the top down.
fn place(
    solids: Query<Entity, (With<Position>, Linked)>,
    parents: Query<&ChildOf>,
    mut places: Query<(Ref<Transform>, &mut GlobalTransform)>,
    mut done: Local<EntityHashSet>,
    mut line: Local<Vec<Entity>>,
) {
    let above = |entity: Entity| parents.get(entity).ok().map(ChildOf::parent);
    done.clear();
    for solid in &solids {
        let left = |entity: &Entity| !done.contains(entity);
        let mut next = Some(solid).filter(left);
        while let Some(entity) = next {
            line.push(entity);
            next = above(entity).filter(left);
        }
        for entity in line.drain(..).rev() {
            done.insert(entity);
            let from = match above(entity).map(|above| places.get(above)) {
                None => None,
                Some(Ok((_, above))) => Some(*above),
                // It hangs on something that is nowhere.
                Some(Err(_)) => continue,
            };
            let Ok((own, mut place)) = places.get_mut(entity) else {
                continue;
            };
            // As Bevy does: what is at the top counts as moved when it was touched, all else when it is elsewhere.
            match from {
                None if own.is_changed() => *place = GlobalTransform::from(*own),
                None => drop(place.set_if_neq(GlobalTransform::from(*own))),
                Some(above) => drop(place.set_if_neq(above.mul_transform(*own))),
            }
        }
    }
}
