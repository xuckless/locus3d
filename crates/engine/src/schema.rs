//! JSON schemas of the authored types, in the form `author` reads and writes them. `bevy_remote` has an exporter too, but
//! its schemas describe the types and not their JSON (enum variants, newtypes and vectors are written differently).

use std::any::TypeId;
use std::ops::RangeInclusive;

use bevy::reflect::enums::VariantInfo;
use bevy::reflect::{NamedField, ReflectSerialize, TypeInfo, TypeRegistry};
use serde_json::{Map, Value, json};

/// How the primitive types look, by type path.
const PRIMITIVES: &[(&[&str], &str)] = &[
    (&["f32", "f64"], "number"),
    (
        &[
            "u8", "u16", "u32", "u64", "usize", "i8", "i16", "i32", "i64", "isize",
        ],
        "integer",
    ),
    (&["bool"], "boolean"),
    (
        &[
            "alloc::string::String",
            "bevy_ecs::name::Name",
            "std::path::PathBuf",
        ],
        "string",
    ),
];

/// Types of a name of their own carry it as the title: four numbers alone don't say that they are a Quat.
pub fn schema(registry: &TypeRegistry, type_id: TypeId) -> Value {
    let Some(info) = registry.get_type_info(type_id) else {
        return json!({});
    };
    let path = info.type_path();
    if let Some((_, name)) = PRIMITIVES.iter().find(|(paths, _)| paths.contains(&path)) {
        return json!({ "type": name });
    }
    let of = |type_id| schema(registry, type_id);
    let list = |items: Vec<Value>| {
        let count = items.len();
        json!({ "type": "array", "prefixItems": items, "minItems": count, "maxItems": count })
    };
    let object = |fields: Vec<(&str, Value)>| {
        let fields: Map<_, _> = (fields.into_iter())
            .map(|(name, of)| (name.to_owned(), of))
            .collect();
        json!({ "type": "object", "properties": fields, "additionalProperties": false })
    };
    // A number may say its range, as in `#[reflect(@0.0..=1.0_f32)]`.
    let field = |field: &NamedField| {
        let mut schema = of(field.type_id());
        if let Some(range) = field.get_attribute::<RangeInclusive<f32>>() {
            let number = match schema.get("anyOf") {
                Some(_) => &mut schema["anyOf"][1],
                None => &mut schema,
            };
            number["minimum"] = json!(range.start());
            number["maximum"] = json!(range.end());
        }
        (field.name(), schema)
    };
    let mut schema = match info {
        // glam writes vectors and quaternions as arrays.
        TypeInfo::Struct(info) if path.starts_with("glam::") => {
            list(info.iter().map(|field| of(field.type_id())).collect())
        }
        TypeInfo::Struct(info) => object(info.iter().map(field).collect()),
        TypeInfo::TupleStruct(info) if info.field_len() == 1 => {
            of(info.field_at(0).expect("one field").type_id())
        }
        TypeInfo::TupleStruct(info) => list(info.iter().map(|field| of(field.type_id())).collect()),
        TypeInfo::Tuple(info) => list(info.iter().map(|field| of(field.type_id())).collect()),
        TypeInfo::List(info) => json!({ "type": "array", "items": of(info.item_ty().id()) }),
        TypeInfo::Array(info) => list(vec![of(info.item_ty().id()); info.capacity()]),
        TypeInfo::Set(info) => json!({ "type": "array", "items": of(info.value_ty().id()) }),
        TypeInfo::Map(info) => {
            json!({ "type": "object", "additionalProperties": of(info.value_ty().id()) })
        }
        TypeInfo::Enum(info) if path.starts_with("core::option::Option<") => {
            let Some(VariantInfo::Tuple(some)) = info.variant("Some") else {
                return json!({});
            };
            json!({ "anyOf": [{ "type": "null" }, of(some.field_at(0).expect("one field").type_id())] })
        }
        TypeInfo::Enum(info) => {
            let variant = |variant: &VariantInfo| {
                let value = match variant {
                    VariantInfo::Unit(unit) => return json!({ "const": unit.name() }),
                    VariantInfo::Struct(fields) => object(fields.iter().map(field).collect()),
                    VariantInfo::Tuple(fields) if fields.field_len() == 1 => {
                        of(fields.field_at(0).expect("one field").type_id())
                    }
                    VariantInfo::Tuple(fields) => {
                        list(fields.iter().map(|field| of(field.type_id())).collect())
                    }
                };
                let mut schema = object(vec![(variant.name(), value)]);
                schema["required"] = json!([variant.name()]);
                schema
            };
            json!({ "oneOf": info.iter().map(variant).collect::<Vec<_>>() })
        }
        TypeInfo::Opaque(_) => {
            // Its own Serialize decides, and reflection can't look into that: the default shows the form.
            debug_assert!(
                registry
                    .get_type_data::<ReflectSerialize>(type_id)
                    .is_some(),
                "{path}"
            );
            json!({})
        }
    };
    let short = info.type_path_table().short_path();
    // Not Vec<...> and the like, whose schema says it all.
    if !short.contains(['<', '[', '(']) {
        schema["title"] = short.into();
    }
    schema
}
