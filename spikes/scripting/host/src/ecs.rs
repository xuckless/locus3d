//! The ECS side of the WIT interface. Both script hosts call this one implementation.

use crate::report::{ScriptEvent, ScriptLog};
use bevy::{
    ecs::{component::ComponentId, query::QueryBuilder, reflect::ReflectComponent},
    prelude::*,
};
use std::path::{Path, PathBuf};

wasmtime::component::bindgen!({
    path: "../wit",
    world: "script",
    imports: { default: trappable },
});

pub mod wit {
    pub use super::locus::script::{ecs, logging};
}
use wit::ecs::EcsError;

/// Floats per entity in the bulk transform calls.
const STRIDE: usize = 10;

enum Phase {
    /// `world` is an empty stand-in; ECS calls are errors.
    Outside,
    /// `world` is the game's world, on loan for one tick.
    Ticking,
}

/// The state behind a script's imports.
pub struct EcsHost {
    world: World,
    phase: Phase,
    /// The script that is running, for its log lines.
    script: PathBuf,
}

impl EcsHost {
    pub fn new() -> Self {
        Self {
            world: World::new(),
            phase: Phase::Outside,
            script: PathBuf::new(),
        }
    }

    /// Takes the game world for a tick of `script`. Swapping it in keeps the engines' host state `'static`
    /// without a raw pointer. Every `enter` needs a `leave` with the same world.
    pub fn enter(&mut self, script: &Path, world: &mut World) {
        script.clone_into(&mut self.script);
        std::mem::swap(&mut self.world, world);
        self.phase = Phase::Ticking;
    }

    pub fn leave(&mut self, world: &mut World) {
        std::mem::swap(&mut self.world, world);
        self.phase = Phase::Outside;
    }

    fn world(&mut self) -> wasmtime::Result<&mut World> {
        match self.phase {
            Phase::Ticking => Ok(&mut self.world),
            Phase::Outside => Err(wasmtime::Error::msg(
                "the engine can only be called inside tick",
            )),
        }
    }
}

type Outcome<T> = wasmtime::Result<Result<T, EcsError>>;

fn component(
    world: &mut World,
    name: &str,
) -> Result<(ComponentId, ReflectComponent, ReflectDefault), EcsError> {
    let registry = world.resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    let found = registry
        .get_with_short_type_path(name)
        .or_else(|| registry.get_with_type_path(name))
        .and_then(|r| {
            Some((
                r.data::<ReflectComponent>()?.clone(),
                r.data::<ReflectDefault>()?.clone(),
            ))
        });
    let (reflect, default) = found.ok_or(EcsError::UnknownComponent)?;
    Ok((reflect.register_component(world), reflect, default))
}

fn transform_mut(world: &mut World, entity: u64) -> Result<Mut<'_, Transform>, EcsError> {
    let entity = Entity::try_from_bits(entity).ok_or(EcsError::NoSuchEntity)?;
    let entity = world
        .get_entity_mut(entity)
        .map_err(|_| EcsError::NoSuchEntity)?;
    entity.into_mut::<Transform>().ok_or(EcsError::NoTransform)
}

fn transform(world: &World, entity: u64) -> Result<&Transform, EcsError> {
    let entity = Entity::try_from_bits(entity).ok_or(EcsError::NoSuchEntity)?;
    let entity = world
        .get_entity(entity)
        .map_err(|_| EcsError::NoSuchEntity)?;
    entity.get::<Transform>().ok_or(EcsError::NoTransform)
}

impl wit::ecs::Host for EcsHost {
    fn query(&mut self, components: Vec<String>) -> Outcome<Vec<u64>> {
        let world = self.world()?;
        let ids: Result<Vec<_>, _> = components
            .iter()
            .map(|name| component(world, name).map(|(id, ..)| id))
            .collect();
        Ok(ids.map(|ids| {
            let mut query = QueryBuilder::<Entity>::new(world);
            for id in ids {
                query.with_id(id);
            }
            query.build().iter(world).map(Entity::to_bits).collect()
        }))
    }

    fn get_transform(&mut self, entity: u64) -> Outcome<wit::ecs::Transform> {
        Ok(transform(self.world()?, entity).map(|t| (*t).into()))
    }

    fn set_transform(&mut self, entity: u64, value: wit::ecs::Transform) -> Outcome<()> {
        Ok(transform_mut(self.world()?, entity).map(|mut t| *t = value.into()))
    }

    fn read_transforms(&mut self, entities: Vec<u64>) -> Outcome<Vec<f32>> {
        let world = self.world()?;
        let mut floats = Vec::with_capacity(entities.len() * STRIDE);
        for entity in entities {
            match transform(world, entity) {
                Ok(t) => {
                    floats.extend(t.translation.to_array());
                    floats.extend(t.rotation.to_array());
                    floats.extend(t.scale.to_array());
                }
                Err(error) => return Ok(Err(error)),
            }
        }
        Ok(Ok(floats))
    }

    fn write_transforms(&mut self, entities: Vec<u64>, values: Vec<f32>) -> Outcome<()> {
        let world = self.world()?;
        if values.len() != entities.len() * STRIDE {
            return Ok(Err(EcsError::WrongLength));
        }
        Ok(entities
            .iter()
            .zip(values.as_chunks::<STRIDE>().0)
            .try_for_each(|(&entity, v)| {
                *transform_mut(world, entity)? = Transform {
                    translation: Vec3::from_slice(v),
                    rotation: Quat::from_slice(&v[3..]),
                    scale: Vec3::from_slice(&v[7..]),
                };
                Ok(())
            }))
    }

    fn spawn(&mut self, components: Vec<String>, at: wit::ecs::Transform) -> Outcome<u64> {
        let world = self.world()?;
        // Resolve every name first, so an unknown one leaves nothing half-spawned.
        let found: Result<Vec<_>, _> = components
            .iter()
            .map(|name| component(world, name))
            .collect();
        Ok(found.map(|found| {
            let registry = world.resource::<AppTypeRegistry>().clone();
            let registry = registry.read();
            let mut entity = world.spawn_empty();
            for (_, reflect, default) in found {
                reflect.insert(
                    &mut entity,
                    default.default().as_partial_reflect(),
                    &registry,
                );
            }
            entity.insert(Transform::from(at)).id().to_bits()
        }))
    }

    fn despawn(&mut self, entity: u64) -> Outcome<()> {
        let world = self.world()?;
        let gone = Entity::try_from_bits(entity).is_some_and(|entity| world.despawn(entity));
        Ok(gone.then_some(()).ok_or(EcsError::NoSuchEntity))
    }
}

impl wit::logging::Host for EcsHost {
    fn log(&mut self, level: wit::logging::Level, message: String) -> wasmtime::Result<()> {
        let said = ScriptEvent::Said(self.script.clone(), level, message);
        self.world()?.resource_mut::<ScriptLog>().0.push(said);
        Ok(())
    }
}

impl From<Transform> for wit::ecs::Transform {
    fn from(t: Transform) -> Self {
        let vec3 = |v: Vec3| wit::ecs::Vec3 {
            x: v.x,
            y: v.y,
            z: v.z,
        };
        let r = t.rotation;
        Self {
            translation: vec3(t.translation),
            rotation: wit::ecs::Quat {
                x: r.x,
                y: r.y,
                z: r.z,
                w: r.w,
            },
            scale: vec3(t.scale),
        }
    }
}

impl From<wit::ecs::Transform> for Transform {
    fn from(t: wit::ecs::Transform) -> Self {
        let vec3 = |v: wit::ecs::Vec3| Vec3::new(v.x, v.y, v.z);
        let r = t.rotation;
        Self {
            translation: vec3(t.translation),
            rotation: Quat::from_xyzw(r.x, r.y, r.z, r.w),
            scale: vec3(t.scale),
        }
    }
}
