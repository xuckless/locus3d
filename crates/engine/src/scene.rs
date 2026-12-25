//! Scene files: the records of a scene as BSN text, Bevy's scene notation. Bevy 0.20 can't read or write BSN files yet, so
//! Jackdaw's parser and writer (the `jackdaw_bsn` crate) do the text. Only this module knows the format.
//!
//! Its values are read strictly, through the same JSON that commands take: Jackdaw's own reader skips what it doesn't
//! understand, and a scene opened that way and saved would be missing it.

use std::any::TypeId;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::{fs, io};

use bevy::prelude::*;
use bevy::reflect::enums::VariantInfo;
use bevy::reflect::{TypeInfo, TypeRegistry};
use jackdaw_bsn::{
    BsnField, BsnPatch, BsnTupleStructData, BsnValue, SceneBsnAst, component_to_bsn_patch,
    emit_scene_checked, parse_bsn_text,
};
use locus_protocol::{CommandError, Components, Id};
use serde_json::{Value, json};

use crate::animation;
use crate::author::Authored;
use crate::behaviour;
use crate::cameras;
use crate::cells::{self, Store};
use crate::edit::{self, History, Record, Records, Saved, complete};
use crate::ids::Ids;
use crate::instance::{self, Source, Templates};
use crate::mode::Game;
use crate::script::{Project, inside};
use crate::terrain;

/// The entity's lasting id in a file.
const ID: &str = "locus::Id";
/// The components an entity would have, from what the others bring along or from an instance's own file, and has not.
const WITHOUT: &str = "locus::Without";

/// The file the scene came from or was last saved to.
#[derive(Resource, Default)]
pub struct SceneFile(pub Option<PathBuf>);

/// Beside it first, so that a crash or a full disk leaves the old file whole.
pub fn write_whole(path: &Path, content: impl AsRef<[u8]>) -> io::Result<()> {
    let mut beside = OsString::from(path);
    beside.push(".new");
    fs::write(&beside, content)?;
    fs::rename(&beside, path)
}

pub fn file_error(path: &Path, error: impl ToString) -> CommandError {
    CommandError::File(format!("{}: {}", path.display(), error.to_string()))
}

pub fn new(world: &mut World) {
    show(world, &Records::new(), None, Store::default());
}

/// Shows a small lit scene, for an engine started without a file.
pub fn demo(world: &mut World) {
    let registry = world.resource::<AppTypeRegistry>().read();
    let records = from_text(include_str!("demo.bsn"), world.resource(), &registry, 0);
    drop(registry);
    show(
        world,
        &records.expect("the demo scene is right"),
        None,
        Store::default(),
    );
}

/// Puts a scene in place of the current one.
pub fn show(world: &mut World, records: &Records, file: Option<PathBuf>, cells: Store) {
    terrain::forget(world);
    world.insert_resource(SceneFile(file));
    cells::show(world, records, cells);
    world.resource_mut::<History>().restart();
    cameras::start_from_scene_camera(world);
}

pub fn open(world: &mut World, path: &Path) -> Result<(), CommandError> {
    let text = fs::read_to_string(path).map_err(|error| file_error(path, error))?;
    let registry = world.resource::<AppTypeRegistry>().read();
    let (cells, next) = Store::of(path).map_err(CommandError::File)?;
    let next = next.max(world.resource::<Ids>().next);
    let Project(project) = world.resource();
    let source = Source {
        project,
        kinds: world.resource(),
        registry: &registry,
        assets: world.resource(),
    };
    // The files as they are now. Those of the scene before went with its history.
    let mut templates = Templates::default();
    let records = from_text(&text, source.kinds, &registry, next).and_then(|records| {
        let scene = instance::name_in(project, path);
        templates.need_all(&records, scene.as_deref(), source)?;
        for (id, saved) in &records {
            // Renamed in Blender since; the rest of the scene is as good as ever.
            if let Some(Saved::Own(record)) = saved
                && let Err(error) = animation::check(&templates, project, &record.components)
                    .and_then(|()| behaviour::check(project, &record.components))
            {
                warn!("entity {}: {error}", id.0);
            }
        }
        Ok(records)
    });
    drop(registry);
    let records = records.map_err(|error| file_error(path, error))?;
    // No entity of the old scene may be left when the new files are there.
    show(world, &Records::new(), None, Store::default());
    world.insert_resource(templates);
    world.resource_mut::<Ids>().next = next;
    show(world, &records, Some(path.into()), cells);
    Ok(())
}

/// Reads the files of the instances and models that records name, and that no other has named yet.
pub fn need(world: &mut World, records: &Records) -> Result<(), String> {
    world.resource_scope(|world, mut templates: Mut<Templates>| {
        let registry = world.resource::<AppTypeRegistry>().read();
        let Project(project) = world.resource();
        let source = Source {
            project,
            kinds: world.resource(),
            registry: &registry,
            assets: world.resource(),
        };
        let scene = world.resource::<SceneFile>().0.as_ref();
        let scene = scene.and_then(|scene| instance::name_in(project, scene));
        templates.need_all(records, scene.as_deref(), source)
    })
}

pub fn save(world: &mut World, path: Option<&Path>) -> Result<(), CommandError> {
    let path = path
        .or(world.resource::<SceneFile>().0.as_deref())
        .ok_or(CommandError::NoPath)?
        .to_owned();
    let before = world.resource::<Game>().before();
    let played = before.map(|(records, cells)| (records.clone(), cells.clone()));
    let is_played = played.is_some();
    let (records, cells) = played.unwrap_or_else(|| (edit::read_all(world), cells::store(world)));
    let Project(project) = world.resource();
    if let Some(name) = instance::name_in(project, &path)
        && world.resource::<Templates>().stands_in(&name, &records)
    {
        return Err(file_error(
            &path,
            "it stands in this scene, which would then stand in itself",
        ));
    }
    let registry = world.resource::<AppTypeRegistry>().read();
    let text = to_text(&records, world.resource(), &registry);
    drop(registry);
    let text = text.map_err(|error| file_error(&path, error))?;
    let own = |saved| match saved {
        &Some(Saved::Own(ref record)) => Some(record),
        _ => None,
    };
    let scene = records.values().chain(cells.in_memory()).filter_map(own);
    terrain::save(world, scene)?;
    let mut saved = cells.clone();
    // Before the scene, which names what is in them.
    saved.save(&path, world)?;
    match is_played {
        true => world.resource_mut::<Game>().mark_saved(saved),
        false => cells::mark_saved(world, &cells, saved),
    }
    make_room(&world.resource::<Project>().0, &path)
        .and_then(|()| write_whole(&path, &text))
        .map_err(|error| file_error(&path, error))?;
    world.resource_mut::<History>().mark_saved();
    world.insert_resource(SceneFile(Some(path)));
    // The file may be one that is used as an instance next.
    instance::refresh(world);
    Ok(())
}

/// Makes the directory of a file that is in the project. Elsewhere a missing one is a mistake in the path.
fn make_room(project: &Path, file: &Path) -> io::Result<()> {
    let (project, file) = (std::path::absolute(project)?, std::path::absolute(file)?);
    match (file.parent(), file.strip_prefix(&project)) {
        (Some(directory), Ok(within)) if inside(within) => fs::create_dir_all(directory),
        _ => Ok(()),
    }
}

pub fn to_text(
    records: &Records,
    kinds: &Authored,
    registry: &TypeRegistry,
) -> Result<String, String> {
    let mut children: BTreeMap<Option<Id>, Vec<Id>> = BTreeMap::new();
    for (id, saved) in records {
        let parent = match saved.as_ref() {
            Some(Saved::Own(record)) => record.parent,
            Some(Saved::Changed { instance, .. }) => Some(*instance),
            None => return Err("a scene can't hold a deleted entity".into()),
        };
        children.entry(parent).or_default().push(*id);
    }
    let mut document = SceneBsnAst::default();
    for id in children.get(&None).into_iter().flatten() {
        let node = write_entity(&mut document, *id, records, &children, kinds, registry)?;
        document.add_to_roots(node);
    }
    let text = emit_scene_checked(&document).map_err(|error| error.to_string())?;
    // The writer leaves out or alters what BSN can't say, with a warning in the log at most.
    match from_text(&text, kinds, registry, 0) {
        Ok(back) if back == *records => Ok(text),
        Ok(_) => Err("a value in the scene can't be written in a scene file".into()),
        Err(error) => Err(format!(
            "a value in the scene can't be written in a scene file: {error}"
        )),
    }
}

fn write_entity(
    document: &mut SceneBsnAst,
    id: Id,
    records: &Records,
    children: &BTreeMap<Option<Id>, Vec<Id>>,
    kinds: &Authored,
    registry: &TypeRegistry,
) -> Result<Entity, String> {
    let (components, without) = match records[&id].as_ref().expect("listed as a child") {
        Saved::Own(record) => {
            let mut gone = record.components.clone();
            complete(&mut gone, kinds, registry);
            gone.retain(|name, _| !record.components.contains_key(name));
            (&record.components, gone.into_keys().collect())
        }
        Saved::Changed {
            components,
            without,
            ..
        } => (components, without.clone()),
    };
    let mut patches = Vec::new();
    if let Some(name) = components.get("Name").and_then(Value::as_str) {
        patches.push(BsnPatch::Name(name.into()));
    }
    patches.push(BsnPatch::TupleStruct(BsnTupleStructData {
        type_path: ID.into(),
        values: vec![BsnValue::Int(id.0.into())],
    }));
    if !without.is_empty() {
        patches.push(BsnPatch::TupleStruct(BsnTupleStructData {
            type_path: WITHOUT.into(),
            values: (without.iter())
                .map(|name| Ok(BsnValue::String(kinds.find(name)?.path.into())))
                .collect::<Result<_, CommandError>>()
                .map_err(|error| error.to_string())?,
        }));
    }
    for (name, value) in components.iter().filter(|(name, _)| *name != "Name") {
        let value = (kinds.find(name))
            .and_then(|kind| kind.read(registry, value))
            .map_err(|error| error.to_string())?;
        patches.push(component_to_bsn_patch(value.as_partial_reflect(), registry));
    }
    if let Some(ids) = children.get(&Some(id)) {
        let nodes = (ids.iter())
            .map(|child| write_entity(document, *child, records, children, kinds, registry))
            .collect::<Result<_, _>>()?;
        patches.push(BsnPatch::Children(nodes));
    }
    Ok(document.create_entity_node(patches))
}

/// Every entity gets what its components bring along, as if it were spawned, but for what `WITHOUT` names. One without an
/// id, written by hand, gets one from `next` on. One whose id is of an instance's making holds
/// what was changed on that entity, and stands right below the instance, wherever the instance's own file has it.
pub fn from_text(
    text: &str,
    kinds: &Authored,
    registry: &TypeRegistry,
    next: u64,
) -> Result<Records, String> {
    let document = parse_bsn_text(text).map_err(|error| error.to_string())?;
    let mut reader = Reader {
        document: &document,
        kinds,
        registry,
        records: Records::new(),
        nameless: Vec::new(),
    };
    for root in &document.roots {
        reader.entity(*root, Parent::None)?;
    }
    let Reader {
        mut records,
        nameless,
        ..
    } = reader;
    for saved in records.values() {
        if let Some(Saved::Changed { instance, .. }) = saved
            && !matches!(records.get(instance), Some(Some(Saved::Own(of))) if instance::file_of(&of.components).is_some())
        {
            return Err(format!(
                "entity {} holds changes to an instance and is none",
                instance.0
            ));
        }
    }
    let mut own = records.keys().filter(|id| !id.is_inner());
    let first = own.next_back().map_or(0, |last| last.0 + 1).max(next);
    let id = |index: usize| Id(first + index as u64);
    for (index, (parent, components)) in nameless.into_iter().enumerate() {
        let parent = match parent {
            Parent::None => None,
            Parent::Known(id) => Some(id),
            Parent::Nameless(index) => Some(id(index)),
        };
        records.insert(id(index), Some(Saved::Own(Record { parent, components })));
    }
    Ok(records)
}

#[derive(Clone, Copy)]
enum Parent {
    None,
    Known(Id),
    /// By place in `Reader::nameless`.
    Nameless(usize),
}

struct Reader<'a> {
    document: &'a SceneBsnAst,
    kinds: &'a Authored,
    registry: &'a TypeRegistry,
    records: Records,
    /// Entities that get their id when all the given ones are known.
    nameless: Vec<(Parent, Components)>,
}

impl Reader<'_> {
    fn entity(&mut self, node: Entity, parent: Parent) -> Result<(), String> {
        let patches = self.document.get_patches(node).ok_or("a broken document")?;
        let mut id = None;
        let mut without = Vec::new();
        let mut components = Components::new();
        let mut children = Vec::new();
        for patch in &patches.0 {
            let (path, value) = match self.document.get_patch(*patch).ok_or("a broken document")? {
                BsnPatch::Name(name) => {
                    components.insert("Name".into(), json!(name));
                    continue;
                }
                BsnPatch::Children(nodes) => {
                    children.extend(nodes);
                    continue;
                }
                BsnPatch::TupleStruct(data) if data.type_path == ID => {
                    let [BsnValue::Int(number)] = data.values[..] else {
                        return Err(format!("{ID} takes one number"));
                    };
                    id = Some(Id(number
                        .try_into()
                        .map_err(|_| format!("{number} is no id"))?));
                    continue;
                }
                BsnPatch::TupleStruct(data) if data.type_path == WITHOUT => {
                    for value in &data.values {
                        let BsnValue::String(name) = value else {
                            return Err(format!("{WITHOUT} takes the names of components"));
                        };
                        let kind = self.kinds.find(name).map_err(|error| error.to_string())?;
                        without.push(kind.name.to_owned());
                    }
                    continue;
                }
                BsnPatch::Type(path) => (path, BsnValue::Type(path.clone())),
                BsnPatch::Struct(data) => (&data.type_path, BsnValue::Struct(data.clone())),
                BsnPatch::TupleStruct(data) => {
                    (&data.type_path, BsnValue::TupleStruct(data.clone()))
                }
                BsnPatch::Base(path) => {
                    return Err(format!(
                        "a scene can't inherit from {path}: put it below an entity with locus::Instance"
                    ));
                }
                BsnPatch::Template(path, _) => {
                    return Err(format!("templates can't be read: @{path}"));
                }
            };
            // An enum's value names its variant: "bevy_camera::visibility::Visibility::Hidden".
            let kind = (self.kinds.find(path))
                .or_else(|error| match path.rsplit_once("::") {
                    Some((path, _)) => self.kinds.find(path).map_err(|_| error),
                    None => Err(error),
                })
                .map_err(|error| error.to_string())?;
            let json = self
                .json(&value, kind.type_id)
                .map_err(|error| format!("{path}: {error}"))?;
            let json = kind
                .normalise(self.registry, &json)
                .map_err(|error| format!("{path}: {error}"))?;
            if components.insert(kind.name.into(), json).is_some() {
                return Err(format!("{path} is there twice on one entity"));
            }
        }
        if !id.is_some_and(|id: Id| id.is_inner()) {
            complete(&mut components, self.kinds, self.registry);
            components.retain(|name, _| !without.contains(name));
        }
        instance::check_one(&components)?;
        let this = match id {
            Some(id) => {
                let parent = match parent {
                    Parent::None => None,
                    Parent::Known(id) => Some(id),
                    Parent::Nameless(_) => {
                        return Err(format!("entity {} is under one without an id", id.0));
                    }
                };
                let saved = match (id.is_inner(), parent) {
                    (false, _) => Saved::Own(Record { parent, components }),
                    (true, Some(instance)) => Saved::Changed {
                        instance,
                        components,
                        without,
                    },
                    (true, None) => {
                        return Err(format!("entity {} is not below its instance", id.0));
                    }
                };
                if self.records.insert(id, Some(saved)).is_some() {
                    return Err(format!("the id {} is there twice", id.0));
                }
                Parent::Known(id)
            }
            None => {
                self.nameless.push((parent, components));
                Parent::Nameless(self.nameless.len() - 1)
            }
        };
        children
            .into_iter()
            .try_for_each(|child| self.entity(child, this))
    }

    /// A BSN value of a type, in the JSON that commands use for it.
    fn json(&self, value: &BsnValue, type_id: TypeId) -> Result<Value, String> {
        let info = self
            .registry
            .get_type_info(type_id)
            .ok_or("a type the engine does not know")?;
        let path = info.type_path();
        let misfit = || format!("a {path} can't be {value:?}");
        let list = |values: &[BsnValue], types: Vec<TypeId>| {
            if values.len() != types.len() {
                return Err(format!("a {path} takes {} values", types.len()));
            }
            let values = values
                .iter()
                .zip(types)
                .map(|(value, type_id)| self.json(value, type_id));
            Ok(Value::Array(values.collect::<Result<_, String>>()?))
        };
        // One value is written bare, more as a list.
        let tuple = |values: &[BsnValue], types: Vec<TypeId>| match (values, &types[..]) {
            ([value], [type_id]) => self.json(value, *type_id),
            _ => list(values, types),
        };
        let fields = |given: &[BsnField], find: &dyn Fn(&str) -> Option<TypeId>| {
            let field = |field: &BsnField| {
                let type_id = find(&field.name)
                    .ok_or_else(|| format!("{path} has no field {}", field.name))?;
                Ok((field.name.clone(), self.json(&field.value, type_id)?))
            };
            Ok::<_, String>(Value::Object(
                given.iter().map(field).collect::<Result<_, String>>()?,
            ))
        };
        let variant_name = |path: &str| path.rsplit("::").next().unwrap_or(path).to_owned();
        let default = || {
            let default = (self.registry.get_type_data::<ReflectDefault>(type_id))?.default();
            Some(BsnValue::from_reflect(
                default.as_partial_reflect(),
                self.registry,
            ))
        };
        // In a list, what is at its default is not written.
        let whole = |given: &[BsnField]| {
            let mut whole = given.to_vec();
            if let Some(BsnValue::Struct(default)) = default() {
                let is_left_out = |field: &BsnField| given.iter().all(|one| one.name != field.name);
                whole.extend(default.fields.0.into_iter().filter(is_left_out));
            }
            whole
        };
        match (info, value) {
            (TypeInfo::Enum(info), BsnValue::Type(path)) => match variant_name(path) {
                none if none == "None" && info.type_path().starts_with("core::option::Option<") => {
                    Ok(Value::Null)
                }
                name => Ok(json!(name)),
            },
            (TypeInfo::Enum(info), BsnValue::Struct(data)) => {
                let name = variant_name(&data.type_path);
                let Some(VariantInfo::Struct(variant)) = info.variant(&name) else {
                    return Err(misfit());
                };
                let find = |field: &str| Some(variant.field(field)?.type_id());
                Ok(json!({ name: fields(&data.fields.0, &find)? }))
            }
            (TypeInfo::Enum(info), BsnValue::TupleStruct(data)) => {
                let name = variant_name(&data.type_path);
                let Some(VariantInfo::Tuple(variant)) = info.variant(&name) else {
                    return Err(misfit());
                };
                let types = variant.iter().map(|field| field.type_id()).collect();
                let value = tuple(&data.values, types)?;
                match path.starts_with("core::option::Option<") {
                    true => Ok(value),
                    false => Ok(json!({ name: value })),
                }
            }
            // glam's types are arrays in JSON.
            (TypeInfo::Struct(info), BsnValue::Struct(data)) if path.starts_with("glam::") => {
                let whole = whole(&data.fields.0);
                let given = |field: &bevy::reflect::NamedField| {
                    let given = whole.iter().find(|given| given.name == field.name());
                    let given =
                        given.ok_or_else(|| format!("a {path} without {}", field.name()))?;
                    self.json(&given.value, field.type_id())
                };
                if whole.len() != info.field_len() {
                    return Err(misfit());
                }
                Ok(Value::Array(
                    info.iter().map(given).collect::<Result<_, String>>()?,
                ))
            }
            (TypeInfo::Struct(info), BsnValue::Struct(data)) => {
                let find = |name: &str| Some(info.field(name)?.type_id());
                fields(&whole(&data.fields.0), &find)
            }
            // All of it at its default.
            (TypeInfo::Struct(_) | TypeInfo::TupleStruct(_), BsnValue::Type(_)) => {
                self.json(&default().ok_or_else(misfit)?, type_id)
            }
            (TypeInfo::TupleStruct(info), BsnValue::TupleStruct(data)) => tuple(
                &data.values,
                info.iter().map(|field| field.type_id()).collect(),
            ),
            (TypeInfo::Tuple(info), BsnValue::List(values)) => {
                list(values, info.iter().map(|field| field.type_id()).collect())
            }
            (TypeInfo::Array(info), BsnValue::List(values)) => {
                list(values, vec![info.item_ty().id(); info.capacity()])
            }
            (TypeInfo::List(info), BsnValue::List(values)) => {
                list(values, vec![info.item_ty().id(); values.len()])
            }
            (TypeInfo::Set(info), BsnValue::List(values)) => {
                list(values, vec![info.value_ty().id(); values.len()])
            }
            (TypeInfo::Map(info), BsnValue::Map(entries)) => {
                let entry = |(key, value): &(BsnValue, BsnValue)| match key {
                    BsnValue::String(key) => {
                        Ok((key.clone(), self.json(value, info.value_ty().id())?))
                    }
                    _ => Err(misfit()),
                };
                Ok(Value::Object(
                    entries.iter().map(entry).collect::<Result<_, String>>()?,
                ))
            }
            (TypeInfo::Opaque(_), BsnValue::Float(number)) => Ok(json!(number)),
            (TypeInfo::Opaque(_), BsnValue::Int(number)) => {
                Ok(json!(i64::try_from(*number).map_err(|_| misfit())?))
            }
            (TypeInfo::Opaque(_), BsnValue::Bool(value)) => Ok(json!(value)),
            (TypeInfo::Opaque(_), BsnValue::String(value)) => Ok(json!(value)),
            _ => Err(misfit()),
        }
    }
}
