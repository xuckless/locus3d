//! What scripts can do to the world: the one implementation of `script.wit` behind both languages.

use avian3d::prelude::{
    AngularVelocity, Forces, LinearVelocity, RigidBody, Sensor, SpatialQuery, SpatialQueryFilter,
    WriteRigidBodyForces,
};
use bevy::ecs::system::SystemState;
use bevy::prelude::*;
use locus_protocol::{Amount, Command, CommandError, Components, Id, Level, Reply};
use serde_json::Value;

use crate::author::{Authored, component_of};
use crate::bones::{self, Found};
use crate::character::Stance;
use crate::ids::{Ids, owner};
use crate::origin::{self, Origin};
use crate::script::Project;
use crate::{
    action, animation, behaviour, cameras, edit, effect, graph, input, mind, saves, shape, signal,
    sound, words,
};

wasmtime::component::bindgen!({
    path: "src/script/script.wit",
    world: "script",
});

pub use locus::script as wit;

/// Numbers an entity in the bulk calls.
const STRIDE: usize = 10;

enum Phase {
    /// `world` is an empty stand-in; the engine is out of reach.
    Outside,
    /// `world` is the engine's own, on loan for one tick.
    Ticking,
}

/// The state behind a script's imports.
pub struct Host {
    world: World,
    phase: Phase,
    /// What scripts said and nobody has taken yet.
    pub said: Vec<(Level, String)>,
}

type Outcome<T> = Result<T, String>;

fn told(error: CommandError) -> String {
    error.to_string()
}

/// To be read.
fn found(world: &World, id: u64) -> Outcome<Found> {
    let found = world.resource::<Ids>().get(Id(id));
    found.ok_or_else(|| told(CommandError::NoEntity(Id(id))))
}

/// To be changed.
fn entity(world: &mut World, id: u64) -> Outcome<Entity> {
    bones::wake(world, Id(id)).ok_or_else(|| told(CommandError::NoEntity(Id(id))))
}

fn vec3((x, y, z): wit::physics::Vec3) -> Outcome<Vec3> {
    let vector = Vec3 { x, y, z };
    (vector.is_finite().then_some(vector))
        .ok_or_else(|| format!("{vector} is no vector: every number must be finite"))
}

/// The body of an entity, if it is of a kind that `fits`.
fn body(world: &World, id: u64, fits: fn(&RigidBody) -> bool, needs: &str) -> Outcome<Entity> {
    let entity = found(world, id)?.whole();
    match entity.and_then(|entity| Some((entity, world.get::<RigidBody>(entity)?))) {
        Some((entity, body)) if fits(body) => Ok(entity),
        Some((_, body)) => Err(format!("entity {id} has a {body:?} RigidBody; {needs}")),
        None => Err(format!("entity {id} has no RigidBody; {needs}")),
    }
}

impl Host {
    pub fn new() -> Self {
        Self {
            world: World::new(),
            phase: Phase::Outside,
            said: Vec::new(),
        }
    }

    /// Takes the engine's world for a tick. Swapping it in keeps the host `'static`, as both engines want it, without a
    /// raw pointer. Every `enter` needs a `leave` with the same world.
    pub fn enter(&mut self, world: &mut World) {
        std::mem::swap(&mut self.world, world);
        self.phase = Phase::Ticking;
    }

    pub fn leave(&mut self, world: &mut World) {
        std::mem::swap(&mut self.world, world);
        self.phase = Phase::Outside;
    }

    fn world(&mut self) -> Outcome<&mut World> {
        match self.phase {
            Phase::Ticking => Ok(&mut self.world),
            Phase::Outside => Err(
                "the engine can only be called inside tick and the functions that signals call"
                    .into(),
            ),
        }
    }

    fn edit(&mut self, command: Command) -> Outcome<Reply> {
        edit::carry_out(self.world()?, &command, None).map_err(told)
    }
}

fn components(json: &str) -> Outcome<Components> {
    serde_json::from_str(json)
        .map_err(|error| format!("components are given as an object by type name: {error}"))
}

/// A component as scripts see it.
fn in_world(world: &World, entity: Entity, name: &str, value: Value) -> Value {
    let mut one = Components::from([(name.to_owned(), value)]);
    origin::out(world, entity, &mut one);
    one.remove(name).expect("just put in")
}

/// Where the Transform of an entity counts from, seen from the engine's zero.
fn zero(world: &World, entity: Entity) -> Vec3 {
    match world.get::<ChildOf>(entity) {
        Some(_) => Vec3::ZERO,
        None => world.resource::<Origin>().0,
    }
}

impl wit::entities::Host for Host {
    fn query(&mut self, with: Vec<String>, without: Vec<String>) -> Outcome<Vec<u64>> {
        let found = edit::find(self.world()?, &with, &without).map_err(told)?;
        Ok(found.into_iter().map(|id| id.0).collect())
    }

    fn get(&mut self, id: u64, component: String) -> Outcome<Option<String>> {
        let world = self.world()?;
        let found = found(world, id)?;
        let registry = world.resource::<AppTypeRegistry>().read();
        let kind = world.resource::<Authored>().find(&component);
        let kind = kind.map_err(told)?;
        let value = found.value(world, kind, &registry);
        Ok(value.map(|value| match found.whole() {
            Some(entity) => in_world(world, entity, kind.name, value).to_string(),
            None => value.to_string(),
        }))
    }

    /// Straight into the world, unlike the other changes: this is what games do most.
    fn set(&mut self, id: u64, component: String, value: String) -> Outcome<()> {
        let given: Value = serde_json::from_str(&value).map_err(|error| error.to_string())?;
        let world = self.world()?;
        let entity = entity(world, id)?;
        let registry = world.resource::<AppTypeRegistry>().clone();
        let registry = registry.read();
        world.resource_scope(|world, kinds: Mut<Authored>| {
            let kind = kinds.find(&component).map_err(told)?;
            let now = kind
                .capture(&registry, world.entity(entity))
                .ok_or_else(|| told(CommandError::NoComponent(kind.name.into())))?;
            let now = in_world(world, entity, kind.name, now);
            let new = kind.over(&registry, &now, given);
            let normal = kind.normalise(&registry, &new).map_err(told)?;
            if normal != now {
                if kind.name == "Behaviour" {
                    behaviour::check_given(world, &normal)?;
                }
                if ["Animation", "AnimationGraph", "Feet", "Jiggle", "Ragdoll"].contains(&kind.name)
                {
                    let mut all = kinds.capture(&registry, world.entity(entity));
                    all.insert(kind.name.into(), normal);
                    animation::check(world.resource(), &world.resource::<Project>().0, &all)?;
                }
                let new = origin::given(world, entity, kind.name, &new);
                let value = kind.read(&registry, &new).map_err(told)?;
                component_of(&registry, kind.type_id).insert(
                    &mut world.entity_mut(entity),
                    value.as_partial_reflect(),
                    &registry,
                );
                world.flush();
            }
            Ok(())
        })
    }

    fn add(&mut self, id: u64, given: String) -> Outcome<()> {
        let components = components(&given)?;
        let id = Id(id);
        self.edit(Command::Insert { id, components }).map(|_| ())
    }

    fn remove(&mut self, id: u64, components: Vec<String>) -> Outcome<()> {
        let id = Id(id);
        self.edit(Command::Remove { id, components }).map(|_| ())
    }

    fn spawn(&mut self, given: String, parent: Option<u64>) -> Outcome<u64> {
        let spawn = Command::Spawn {
            components: components(&given)?,
            parent: parent.map(Id),
        };
        match self.edit(spawn)? {
            Reply::Spawned(id) => Ok(id.0),
            other => unreachable!("a spawn answers with the id, not {other:?}"),
        }
    }

    fn despawn(&mut self, id: u64) -> Outcome<()> {
        self.edit(Command::Despawn { id: Id(id) }).map(|_| ())
    }

    fn place(&mut self, id: u64) -> Outcome<wit::entities::Vec3> {
        let world = self.world()?;
        let place = cameras::place(world, found(world, id)?).translation();
        Ok((place + world.resource::<Origin>().0).into())
    }

    fn read_transforms(&mut self, entities: Vec<u64>) -> Outcome<Vec<f32>> {
        let world = self.world()?;
        let mut numbers = Vec::with_capacity(entities.len() * STRIDE);
        for id in entities {
            let found = found(world, id)?;
            let transform = found.transform(world);
            let transform = transform.ok_or_else(|| format!("entity {id} has no Transform"))?;
            let zero = zero(world, found.stands_for());
            // A folded bone hangs on something, whatever its figure does.
            let zero = found.whole().map_or(Vec3::ZERO, |_| zero);
            numbers.extend((transform.translation + zero).to_array());
            numbers.extend(transform.rotation.to_array());
            numbers.extend(transform.scale.to_array());
        }
        Ok(numbers)
    }

    fn write_transforms(&mut self, entities: Vec<u64>, values: Vec<f32>) -> Outcome<()> {
        let world = self.world()?;
        if values.len() != entities.len() * STRIDE {
            return Err(format!(
                "a Transform is {STRIDE} numbers; these entities take {}, not {}",
                entities.len() * STRIDE,
                values.len()
            ));
        }
        for (id, numbers) in entities.into_iter().zip(values.as_chunks::<STRIDE>().0) {
            let entity = entity(world, id)?;
            if numbers.iter().any(|number| !number.is_finite()) {
                return Err(format!(
                    "the Transform of entity {id}: every number must be finite"
                ));
            }
            let mut value = Transform {
                translation: Vec3::from_slice(numbers),
                rotation: Quat::from_slice(&numbers[3..]),
                scale: Vec3::from_slice(&numbers[7..]),
            };
            shape::check_transform(&mut value)
                .map_err(|error| format!("the Transform of entity {id}: {error}"))?;
            value.translation -= zero(world, entity);
            *(world.get_mut::<Transform>(entity))
                .ok_or_else(|| format!("entity {id} has no Transform"))? = value;
        }
        Ok(())
    }
}

impl wit::input::Host for Host {
    fn is(&mut self, name: String, moment: wit::input::Moment) -> Outcome<bool> {
        let world = self.world()?;
        if let Ok(action) = action::read(world, &name) {
            return Ok(match moment {
                wit::input::Moment::Down => action.down,
                wit::input::Moment::Pressed => action.pressed,
                wit::input::Moment::Released => action.released,
            });
        }
        input::is(world, &name, moment).map_err(|error| {
            match action::names(world).collect::<Vec<_>>() {
                none if none.is_empty() => told(error),
                actions => format!("{error}; the project's actions are {actions:?}"),
            }
        })
    }

    fn pointer(&mut self) -> Outcome<(f32, f32)> {
        Ok(input::pointer(self.world()?).into())
    }

    fn value(&mut self, action: String) -> Outcome<Vec<f32>> {
        Ok(
            match action::amount(self.world()?, &action).map_err(told)? {
                Amount::One(one) => vec![one],
                Amount::Two(two) => two.into(),
            },
        )
    }

    fn use_context(&mut self, name: String, active: bool) -> Outcome<()> {
        action::use_context(self.world()?, &name, active).map_err(told)
    }

    fn rumble(&mut self, strong: f32, weak: f32, seconds: f32) -> Outcome<()> {
        action::rumble(self.world()?, strong, weak, seconds);
        Ok(())
    }
}

impl wit::physics::Host for Host {
    fn get_velocity(&mut self, id: u64) -> Outcome<wit::physics::Velocity> {
        let world = self.world()?;
        let entity = body(world, id, |_| true, "only bodies have a velocity")?;
        let linear = world
            .get::<LinearVelocity>(entity)
            .expect("comes with a body");
        let angular = world
            .get::<AngularVelocity>(entity)
            .expect("comes with a body");
        Ok(wit::physics::Velocity {
            linear: linear.0.into(),
            angular: angular.0.into(),
        })
    }

    fn set_velocity(&mut self, id: u64, velocity: wit::physics::Velocity) -> Outcome<()> {
        let (linear, angular) = (vec3(velocity.linear)?, vec3(velocity.angular)?);
        let world = self.world()?;
        let moves = |body: &RigidBody| !body.is_static();
        let entity = body(
            world,
            id,
            moves,
            "a velocity takes a Dynamic or Kinematic one",
        )?;
        // A Character's velocity comes from its Stance.
        if let Some(mut stance) = world.get_mut::<Stance>(entity) {
            stance.velocity = linear;
        }
        (world.entity_mut(entity)).insert((LinearVelocity(linear), AngularVelocity(angular)));
        Ok(())
    }

    fn push(&mut self, id: u64, impulse: wit::physics::Vec3) -> Outcome<()> {
        let impulse = vec3(impulse)?;
        let world = self.world()?;
        let entity = body(
            world,
            id,
            RigidBody::is_dynamic,
            "a push takes a Dynamic one",
        )?;
        let mut bodies = world.query::<Forces>();
        let mut body = bodies.get_mut(world, entity).expect("comes with a body");
        body.apply_linear_impulse(impulse);
        Ok(())
    }

    fn cast(
        &mut self,
        start: wit::physics::Vec3,
        direction: wit::physics::Vec3,
        reach: f32,
        ignore: Vec<u64>,
    ) -> Outcome<Option<wit::physics::Hit>> {
        let (start, direction) = (vec3(start)?, vec3(direction)?);
        let direction = Dir3::new(direction)
            .map_err(|_| "the direction can't be zero; [0, -1, 0] is down".to_owned())?;
        let world = self.world()?;
        let origin = world.resource::<Origin>().0;
        let start = start - origin;
        let mut state = SystemState::<SpatialQuery>::new(world);
        let world = &*world;
        let ignored: Vec<Entity> = (ignore.into_iter())
            .filter_map(|id| world.resource::<Ids>().whole(Id(id)))
            .collect();
        let seen = |mut entity| loop {
            if ignored.contains(&entity) || world.get::<Sensor>(entity).is_some() {
                return false;
            }
            match world.get::<ChildOf>(entity) {
                Some(child) => entity = child.parent(),
                None => return true,
            }
        };
        let all = SpatialQueryFilter::default();
        let bodies = state.get(world).map_err(|error| error.to_string())?;
        let hit = bodies.cast_ray_predicate(start, direction, reach, true, &all, &seen);
        Ok(hit.and_then(|hit| {
            Some(wit::physics::Hit {
                entity: owner(world, hit.entity)?.0,
                point: (start + direction * hit.distance + origin).into(),
                normal: hit.normal.into(),
                distance: hit.distance,
            })
        }))
    }
}

impl wit::animation::Host for Host {
    fn animate(&mut self, id: u64, parameters: Vec<(String, f32)>) -> Outcome<()> {
        let world = self.world()?;
        let entity = entity(world, id)?;
        graph::animate(world, entity, parameters.into_iter().collect())
    }
}

impl wit::effects::Host for Host {
    fn burst(
        &mut self,
        file: String,
        at: wit::effects::Vec3,
        direction: wit::effects::Vec3,
    ) -> Outcome<()> {
        let (at, direction) = (vec3(at)?, vec3(direction)?);
        let world = self.world()?;
        let at = at - world.resource::<Origin>().0;
        effect::burst(world, &file, at, direction).map_err(told)
    }
}

impl wit::sounds::Host for Host {
    fn play(&mut self, file: String, at: Option<wit::sounds::Vec3>, sound: String) -> Outcome<()> {
        let at = at.map(vec3).transpose()?;
        let given: Value = serde_json::from_str(&sound).map_err(|error| error.to_string())?;
        let world = self.world()?;
        let origin = world.resource::<Origin>().0;
        sound::play(world, file, at.map(|at| at - origin), &given).map_err(told)
    }

    fn set_volume(&mut self, bus: String, volume: f32) -> Outcome<()> {
        let bus = serde_json::from_value(Value::String(bus)).map_err(|error| error.to_string())?;
        sound::set_volume(self.world()?, bus, volume).map_err(told)
    }
}

impl wit::signals::Host for Host {
    fn emit(&mut self, id: u64, signal: String, data: String) -> Outcome<()> {
        let data: Value = serde_json::from_str(&data).map_err(|error| error.to_string())?;
        signal::emit(self.world()?, Id(id), &signal, |_| data).map_err(told)
    }
}

impl wit::words::Host for Host {
    fn translate(&mut self, key: String, values: String) -> Outcome<String> {
        words::translate(self.world()?, &key, &values).map_err(told)
    }

    fn use_language(&mut self, name: Option<String>) -> Outcome<()> {
        words::choose(self.world()?, name).map_err(told)
    }
}

impl wit::saves::Host for Host {
    fn save_game(&mut self, name: String, about: String) -> Outcome<()> {
        let about: Value = serde_json::from_str(&about).map_err(|error| error.to_string())?;
        saves::ask_to_save(self.world()?, name, about).map_err(told)
    }

    fn load_game(&mut self, name: String) -> Outcome<()> {
        saves::ask_to_load(self.world()?, name).map_err(told)
    }

    fn delete_game(&mut self, name: String) -> Outcome<()> {
        saves::delete(self.world()?, &name).map_err(told)
    }

    fn saved_games(&mut self) -> Outcome<String> {
        serde_json::to_string(&saves::list(self.world()?)).map_err(|error| error.to_string())
    }
}

impl wit::minds::Host for Host {
    fn ask(&mut self, id: u64, question: String) -> Outcome<()> {
        let question = serde_json::from_str(&question).map_err(|error| error.to_string())?;
        mind::ask(self.world()?, Id(id), question)
            .map(drop)
            .map_err(told)
    }
}

impl wit::logging::Host for Host {
    fn log(&mut self, level: wit::logging::Level, text: String) {
        let level = match level {
            wit::logging::Level::Info => Level::Info,
            wit::logging::Level::Warn => Level::Warn,
            wit::logging::Level::Error => Level::Error,
        };
        self.said.push((level, text));
    }
}
