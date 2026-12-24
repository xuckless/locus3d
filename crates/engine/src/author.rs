//! Which component types are authored, and their values as JSON. Only these are listed, edited, saved and put back;
//! everything else on an entity is derived from them.

use std::any::TypeId;
use std::sync::Arc;

use bevy::ecs::reflect::ReflectComponent;
use bevy::prelude::*;
use bevy::reflect::serde::{TypedReflectDeserializer, TypedReflectSerializer};
use bevy::reflect::{
    GetTypeRegistration, ReflectFromReflect, ReflectRef, TypeInfo, TypePath, TypeRegistration,
    TypeRegistry,
};
use locus_protocol::{CommandError, Components};
use serde::de::{DeserializeSeed, Error};
use serde_json::Value;

use crate::origin;

type Check = Box<dyn Fn(&mut dyn Reflect) -> Result<(), String> + Send + Sync>;

/// One authored component type.
pub struct Kind {
    pub type_id: TypeId,
    pub path: &'static str,
    /// What commands call it: the short name, or the path where two types share that.
    pub name: &'static str,
    short: &'static str,
    check: Check,
    /// The authored components Bevy adds with this one, at the values it gives them.
    pub brings: Components,
}

/// All of them. A clone, for another thread, is of the same.
#[derive(Resource, Clone, Default)]
pub struct Authored(Arc<Vec<Kind>>);

pub trait Author {
    /// Makes a component type one that people and agents put on entities. It needs `#[reflect(Component, Default)]`.
    fn author<T: Component + Reflect + TypePath + GetTypeRegistration>(&mut self) -> &mut Self {
        self.author_checked::<T>(|_| Ok(()))
    }

    /// As `author`, with a last word on every value: `check` may repair it or refuse it, saying what is right.
    fn author_checked<T: Component + Reflect + TypePath + GetTypeRegistration>(
        &mut self,
        check: fn(&mut T) -> Result<(), String>,
    ) -> &mut Self;
}

impl Author for App {
    fn author_checked<T: Component + Reflect + TypePath + GetTypeRegistration>(
        &mut self,
        check: fn(&mut T) -> Result<(), String>,
    ) -> &mut Self {
        self.register_type::<T>().init_resource::<Authored>();
        let mut kinds = self.world_mut().resource_mut::<Authored>();
        let kinds = kinds.all();
        kinds.push(Kind {
            type_id: TypeId::of::<T>(),
            path: T::type_path(),
            name: T::short_type_path(),
            short: T::short_type_path(),
            check: Box::new(move |value| check(value.downcast_mut().expect("the kind's own type"))),
            brings: Components::new(),
        });
        let shorts: Vec<_> = kinds.iter().map(|kind| kind.short).collect();
        for kind in kinds {
            let shared = shorts.iter().filter(|short| **short == kind.short).count() > 1;
            kind.name = if shared { kind.path } else { kind.short };
        }
        self
    }
}

impl Authored {
    fn all(&mut self) -> &mut Vec<Kind> {
        Arc::get_mut(&mut self.0).expect("types are made authored before the engine runs")
    }

    pub fn kinds(&self) -> &[Kind] {
        &self.0
    }

    pub fn find(&self, name: &str) -> Result<&Kind, CommandError> {
        (self
            .0
            .iter()
            .find(|kind| kind.name == name || kind.path == name))
        .ok_or_else(|| CommandError::NoType {
            name: name.into(),
            close: close(name, self.0.iter().map(|kind| kind.name)),
        })
    }

    /// Asks Bevy, by adding each type to an entity that is then thrown away, what else comes with it.
    pub fn learn_what_comes_along(world: &mut World) {
        world.resource_scope(|world, mut kinds: Mut<Self>| {
            let registry = world.resource::<AppTypeRegistry>().clone();
            let registry = registry.read();
            for index in 0..kinds.0.len() {
                let kind = &kinds.0[index];
                let default = default_of(&registry, kind);
                let mut entity = world.spawn_empty();
                component_of(&registry, kind.type_id).insert(
                    &mut entity,
                    default.as_partial_reflect(),
                    &registry,
                );
                let entity = entity.id();
                let mut brings = kinds.capture(&registry, world.entity(entity));
                brings.remove(kinds.0[index].name);
                kinds.all()[index].brings = brings;
                world.despawn(entity);
            }
        });
    }

    /// The authored components of an entity.
    pub fn capture(&self, registry: &TypeRegistry, entity: EntityRef) -> Components {
        let value = |kind: &Kind| Some((kind.name.to_owned(), kind.capture(registry, entity)?));
        self.0.iter().filter_map(value).collect()
    }
}

impl Kind {
    /// The value an entity has, if it has one.
    pub fn capture(&self, registry: &TypeRegistry, entity: EntityRef) -> Option<Value> {
        let value = component_of(registry, self.type_id).reflect(entity)?;
        Some(to_json(registry, value.as_partial_reflect()))
    }

    /// `given` with what it leaves out taken from `now`. Only a struct can be given in part.
    pub fn over(&self, registry: &TypeRegistry, now: &Value, given: Value) -> Value {
        let is_struct = matches!(
            registry.get_type_info(self.type_id),
            Some(TypeInfo::Struct(_))
        );
        match (now, given) {
            (Value::Object(now), Value::Object(given)) if is_struct => {
                let mut whole = now.clone();
                whole.extend(given);
                whole.into()
            }
            (_, given) => given,
        }
    }

    /// The component a JSON value stands for. Fields left out get their default.
    pub fn read(
        &self,
        registry: &TypeRegistry,
        json: &Value,
    ) -> Result<Box<dyn Reflect>, CommandError> {
        let mut value = from_json(registry, self.type_id, json)
            .and_then(|mut value| (self.check)(&mut *value).map(|()| value))
            .map_err(|error| self.misfit(registry, &error))?;
        // JSON holds no infinity, but 1e999 reads as one.
        let written = to_json(registry, value.as_partial_reflect());
        if from_json(registry, self.type_id, &written).is_err() {
            return Err(self.misfit(registry, "a number is too large"));
        }
        // What the check repaired must not be repaired again when it is read back.
        (self.check)(&mut *value).map_err(|error| self.misfit(registry, &error))?;
        Ok(value)
    }

    /// `json` in full: every field there, checked.
    pub fn normalise(&self, registry: &TypeRegistry, json: &Value) -> Result<Value, CommandError> {
        let value = self.read(registry, json)?;
        Ok(to_json(registry, value.as_partial_reflect()))
    }

    /// The field at `path`.
    pub fn get(
        &self,
        registry: &TypeRegistry,
        json: &Value,
        path: &str,
    ) -> Result<Value, CommandError> {
        let component = self.read(registry, json)?;
        let field = component
            .reflect_path(path)
            .map_err(|error| self.misfit(registry, &format!("no field at {path:?}: {error}")))?;
        Ok(to_json(registry, field))
    }

    /// Gives an entity this one, with its places in the world.
    pub fn put(
        &self,
        registry: &TypeRegistry,
        world: &mut World,
        entity: Entity,
        json: &Value,
    ) -> Result<(), CommandError> {
        let here = origin::given(world, entity, self.name, json);
        let value = self.read(registry, &here)?;
        component_of(registry, self.type_id).insert(
            &mut world.entity_mut(entity),
            value.as_partial_reflect(),
            registry,
        );
        world.flush();
        Ok(())
    }

    /// `json` with the field at `path` replaced.
    pub fn set(
        &self,
        registry: &TypeRegistry,
        json: &Value,
        path: &str,
        new: &Value,
    ) -> Result<Value, CommandError> {
        let mut component = self.read(registry, json)?;
        let field = component
            .reflect_path_mut(path)
            .map_err(|error| self.misfit(registry, &format!("no field at {path:?}: {error}")))?;
        let now = to_json(registry, field);
        let misfit =
            |error| CommandError::BadValue(format!("{error}; expected something like {now}"));
        let type_id = field
            .get_represented_type_info()
            .expect("a field of a real component")
            .type_id();
        let value = from_json(registry, type_id, new).map_err(misfit)?;
        let field = field
            .try_as_reflect_mut()
            .expect("a field of a real component");
        field.set(value).map_err(|_| misfit("wrong type".into()))?;
        self.normalise(registry, &to_json(registry, component.as_partial_reflect()))
    }

    fn misfit(&self, registry: &TypeRegistry, error: &str) -> CommandError {
        let example = to_json(registry, default_of(registry, self).as_partial_reflect());
        CommandError::BadValue(format!("{error}; expected something like {example}"))
    }

    pub fn default_json(&self, registry: &TypeRegistry) -> Value {
        to_json(registry, default_of(registry, self).as_partial_reflect())
    }
}

pub fn component_of(registry: &TypeRegistry, type_id: TypeId) -> &ReflectComponent {
    registry
        .get_type_data(type_id)
        .expect("authored types reflect Component")
}

fn default_of(registry: &TypeRegistry, kind: &Kind) -> Box<dyn Reflect> {
    let default = registry.get_type_data::<ReflectDefault>(kind.type_id);
    default
        .unwrap_or_else(|| panic!("{} must reflect Default to be authored", kind.path))
        .default()
}

pub fn to_json(registry: &TypeRegistry, value: &dyn PartialReflect) -> Value {
    let json = serde_json::to_value(TypedReflectSerializer::new(value, registry))
        .expect("a reflected type that can't be written as JSON was registered as authored");
    shorten(json)
}

/// Writes an `f32` with the digits it needs, 0.8 and not 0.800000011920929. It reads back as the same `f32`.
pub fn shorten(mut json: Value) -> Value {
    shorten_in(&mut json);
    json
}

fn shorten_in(json: &mut Value) {
    match json {
        Value::Number(number) if number.is_f64() => {
            let exact = number.as_f64().expect("asked above");
            let single = exact as f32;
            if f64::from(single) == exact {
                let short: f64 = single
                    .to_string()
                    .parse()
                    .expect("a printed number reads back");
                *json = short.into();
            }
        }
        Value::Array(items) => items.iter_mut().for_each(shorten_in),
        Value::Object(fields) => fields.values_mut().for_each(shorten_in),
        _ => {}
    }
}

fn from_json(
    registry: &TypeRegistry,
    type_id: TypeId,
    json: &Value,
) -> Result<Box<dyn Reflect>, String> {
    let registration: &TypeRegistration = registry
        .get(type_id)
        .ok_or("a type the engine did not register")?;
    let default = registration.data::<ReflectDefault>();
    // Nothing given at all, which an enum would not read.
    if let (Some(default), Value::Object(fields)) = (default, json)
        && fields.is_empty()
    {
        return Ok(default.default());
    }
    let given = TypedReflectDeserializer::new(registration, registry)
        .deserialize(json)
        .map_err(|error| error.to_string())?;
    whole(registration, given)
}

/// A value from a file, in the form that components have in commands. What it leaves out has its default.
pub fn from_text<T: Reflect>(registry: &TypeRegistry, text: &str) -> serde_json::Result<T> {
    let registration = registry
        .get(TypeId::of::<T>())
        .expect("asked for by the one who registered it");
    let mut json = serde_json::Deserializer::from_str(text);
    let given = TypedReflectDeserializer::new(registration, registry).deserialize(&mut json)?;
    json.end()?;
    let value = whole(registration, given).map_err(serde_json::Error::custom)?;
    let value: T = *value.downcast().expect("its own type");
    match lost(&serde_json::from_str(text)?, &to_json(registry, &value)) {
        Some(at) => Err(serde_json::Error::custom(format!(
            "{at} leaves out something that it needs"
        ))),
        None => Ok(value),
    }
}

/// Where a value that was given is not in what became of it. Bevy takes the default for one that is incomplete further in,
/// and says nothing.
fn lost(given: &Value, kept: &Value) -> Option<String> {
    let below = |name: String, given, kept| Some(name + &lost(given, kept)?);
    match (given, kept) {
        (Value::Object(given), Value::Object(kept)) => given.iter().find_map(|(name, given)| {
            below(
                format!(".{name}"),
                given,
                kept.get(name).unwrap_or(&Value::Null),
            )
        }),
        (Value::Array(given), Value::Array(kept)) => (given.iter().zip(kept).enumerate())
            .find_map(|(index, (given, kept))| below(format!("[{index}]"), given, kept)),
        (Value::Object(_), _) => Some(String::new()),
        _ => None,
    }
}

/// What was given, with its defaults for the rest.
fn whole(
    registration: &TypeRegistration,
    given: Box<dyn PartialReflect>,
) -> Result<Box<dyn Reflect>, String> {
    let given = match given.try_into_reflect() {
        Ok(whole) => return Ok(whole),
        Err(partial) => partial,
    };
    // A struct may be given in part: the rest comes from the default. Lists and the like are taken as they are, as
    // applying one to another only overwrites its first elements.
    let in_part = matches!(
        given.reflect_ref(),
        ReflectRef::Struct(_) | ReflectRef::TupleStruct(_) | ReflectRef::Enum(_)
    );
    if in_part && let Some(default) = registration.data::<ReflectDefault>() {
        let mut value = default.default();
        value
            .try_apply(&*given)
            .map_err(|error| error.to_string())?;
        return Ok(value);
    }
    (registration.data::<ReflectFromReflect>())
        .and_then(|whole| whole.from_reflect(&*given))
        .ok_or_else(|| format!("incomplete {}", registration.type_info().type_path()))
}

/// The names most like `name`, best first.
pub fn close<'a>(name: &str, known: impl Iterator<Item = &'a str>) -> Vec<String> {
    /// Below this, names have nothing to do with each other.
    const ALIKE: f64 = 0.6;
    let name = name.rsplit("::").next().unwrap_or(name).to_lowercase();
    let mut scored: Vec<(f64, &str)> = known
        .map(|known| (strsim::jaro_winkler(&name, &known.to_lowercase()), known))
        .filter(|(score, _)| *score > ALIKE)
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
    scored
        .into_iter()
        .take(3)
        .map(|(_, known)| known.to_owned())
        .collect()
}
