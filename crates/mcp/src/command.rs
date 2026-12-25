//! The protocol's commands as the outside sees them: described from their schema, and read from JSON.

use locus_protocol::Command;
use schemars::schema_for;
use serde_json::{Map, Value, json};

/// The commands a batch takes, as [`Command::Batch`] documents them. Without this list the batch's schema would be any
/// command, itself included, and a schema that refers to itself is more than many MCP clients can read.
const EDITS: &[&str] = &[
    "spawn", "despawn", "insert", "remove", "set", "animate", "revert", "reparent",
];

pub struct Described {
    pub name: String,
    pub description: String,
    /// The schema of its arguments: everything but the `do` tag.
    pub input: Map<String, Value>,
}

/// `"$ref": "#"` means the whole command enum in its own schema, but would mean one tool's arguments here.
fn point_at_edits(schema: &mut Value) {
    match schema {
        Value::Object(map) => {
            if map.get("$ref") == Some(&json!("#")) {
                map.insert("$ref".into(), json!("#/$defs/Edit"));
            }
            map.values_mut().for_each(point_at_edits);
        }
        Value::Array(list) => list.iter_mut().for_each(point_at_edits),
        _ => {}
    }
}

/// The definitions that a schema refers to, itself or through others.
fn used(definitions: &Map<String, Value>, schema: &Value) -> Map<String, Value> {
    let mut used = Map::new();
    let mut open = vec![schema.to_string()];
    while let Some(text) = open.pop() {
        for (name, definition) in definitions {
            if !used.contains_key(name) && text.contains(&format!("\"#/$defs/{name}\"")) {
                used.insert(name.clone(), definition.clone());
                open.push(definition.to_string());
            }
        }
    }
    used
}

/// Every command. Panics only if `Command` stops being a tagged enum of documented structs, which the protocol tests.
pub fn all() -> Vec<Described> {
    let mut schema = schema_for!(Command).to_value();
    point_at_edits(&mut schema);
    let variants = schema["oneOf"].as_array().expect("one schema a command");
    let name_of = |variant: &Value| {
        variant["properties"]["do"]["const"]
            .as_str()
            .expect("a do tag")
            .to_owned()
    };
    let mut definitions = schema["$defs"].as_object().cloned().unwrap_or_default();
    let edits: Vec<&Value> = variants
        .iter()
        .filter(|variant| EDITS.contains(&name_of(variant).as_str()))
        .collect();
    definitions.insert("Edit".into(), json!({"oneOf": edits}));
    variants
        .iter()
        .map(|variant| {
            let mut input = variant.as_object().expect("an object schema").clone();
            input.remove("description");
            let mut required = input["required"].as_array().cloned().unwrap_or_default();
            required.retain(|field| field != "do");
            input.insert("required".into(), json!(required));
            if let Some(Value::Object(properties)) = input.get_mut("properties") {
                properties.remove("do");
            }
            let used = used(&definitions, &json!(input));
            if !used.is_empty() {
                input.insert("$defs".into(), used.into());
            }
            Described {
                name: name_of(variant),
                description: variant["description"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                input,
            }
        })
        .collect()
}

/// Paths are absolute in the protocol; a relative one is the caller's, from the directory this process runs in.
pub fn absolute(mut command: Command) -> Result<Command, String> {
    let path = match &mut command {
        Command::Open { path }
        | Command::Screenshot { path, .. }
        | Command::Film { path, .. }
        | Command::Record { path }
        | Command::Replay { path, .. } => Some(path),
        Command::Save { path } => path.as_mut(),
        _ => None,
    };
    if let Some(path) = path {
        *path = std::path::absolute(&*path).map_err(|error| format!("{path:?}: {error}"))?;
    }
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_are_the_ones_the_batch_names() {
        let commands = all();
        let batch = commands.iter().find(|c| c.name == "batch").unwrap();
        for edit in EDITS {
            assert!(commands.iter().any(|c| c.name == *edit), "{edit}");
            assert!(batch.description.contains(edit), "{edit}");
        }
    }

    #[test]
    fn relative_paths_become_absolute() {
        let here = std::env::current_dir().unwrap();
        let rows = [
            (
                json!({"do": "open", "path": "a.bsn"}),
                json!(here.join("a.bsn")),
            ),
            (json!({"do": "save", "path": "/b/a.bsn"}), json!("/b/a.bsn")),
            (json!({"do": "save"}), Value::Null),
            (
                json!({"do": "screenshot", "path": "s.png"}),
                json!(here.join("s.png")),
            ),
            (
                json!({"do": "film", "id": 1, "path": "walk", "ticks": 60}),
                json!(here.join("walk")),
            ),
            // A field's path inside a component is not a file.
            (
                json!({"do": "set", "id": 1, "component": "Transform", "path": "scale.x", "value": 2}),
                json!("scale.x"),
            ),
        ];
        for (given, path) in rows {
            let command = serde_json::from_value(given.clone()).unwrap();
            assert_eq!(json!(absolute(command).unwrap())["path"], path, "{given}");
        }
    }
}
