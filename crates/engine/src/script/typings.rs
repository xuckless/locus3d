//! What a TypeScript editor needs to know: `locus.d.ts`, with the authored components made from the engine's own schema.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::io;
use std::path::Path;

use bevy::prelude::{AppTypeRegistry, World};
use locus_protocol::Amount;
use serde_json::Value;

use crate::{action, effect, execute, input, material};

const TSCONFIG: &str = include_str!("tsconfig.json");

/// Writes the typings into a project, and a `tsconfig.json` if it has none.
pub fn write(world: &mut World, project: &Path) -> io::Result<()> {
    std::fs::write(project.join("locus.d.ts"), text(world)?)?;
    let config = project.join("tsconfig.json");
    match config.exists() {
        true => Ok(()),
        false => std::fs::write(config, TSCONFIG),
    }
}

fn text(world: &mut World) -> io::Result<String> {
    // Without a frame nobody has read input.json yet.
    action::refresh(world);
    let actions = action::list(world).map_err(io::Error::other)?;
    let mut named = BTreeMap::new();
    let mut components = String::new();
    for of in execute::types(world) {
        let form = typescript(&of.schema, &mut named);
        writeln!(components, "    {:?}: {form};", of.name).expect("a string takes all");
    }
    // What these files hold is no component, but whoever writes one is glad of it.
    for form in [material::form, effect::form] {
        let form = form(&world.resource::<AppTypeRegistry>().read());
        typescript(&form, &mut named);
    }
    let mut text = include_str!("locus.d.ts").to_owned();
    text += "\ndeclare module \"locus\" {\n  /** The components scripts and commands know, by name. */\n";
    text += &format!("  export interface Components {{\n{components}  }}\n\n");
    for (name, form) in &named {
        text += &format!("  export type {name} = {form};\n");
    }
    let keys: Vec<String> = input::names().map(|name| format!("{name:?}")).collect();
    text += &format!(
        "\n  export type Key =\n    | {};\n}}\n",
        keys.join("\n    | ")
    );
    text += "\ndeclare module \"locus\" {\n  /** What the project's input.json has. */\n  export interface Actions {\n";
    for (name, amount) in &actions.values {
        let form = match amount {
            Amount::One(_) => "number",
            Amount::Two(_) => "[number, number]",
        };
        text += &format!("    {name:?}: {form};\n");
    }
    let contexts: Vec<String> = (actions.contexts.iter())
        .map(|context| format!("{:?}", context.name))
        .collect();
    let contexts = match contexts.is_empty() {
        true => "never".into(),
        false => contexts.join(" | "),
    };
    text += &format!("  }}\n  export type Context = {contexts};\n}}\n");
    Ok(text)
}

/// A schema as a TypeScript type. One with a title becomes a type of that name, kept in `named`.
fn typescript(schema: &Value, named: &mut BTreeMap<String, String>) -> String {
    let Some(title) = schema["title"].as_str() else {
        return form(schema, named);
    };
    // Names of the language itself; all that carry them are primitives.
    if schema["type"].is_string() && schema.get("properties").is_none() && schema["type"] != "array"
    {
        return form(schema, named);
    }
    if !named.contains_key(title) {
        let form = form(schema, named);
        named.insert(title.into(), form);
    }
    title.into()
}

fn form(schema: &Value, named: &mut BTreeMap<String, String>) -> String {
    let list = |of: &Value| of.as_array().cloned().unwrap_or_default();
    let mut all = |of: &Value| -> Vec<String> {
        (list(of).iter().map(|schema| typescript(schema, named))).collect()
    };
    if let Some(value) = schema.get("const") {
        return value.to_string();
    }
    for choice in ["oneOf", "anyOf"] {
        if schema.get(choice).is_some() {
            return all(&schema[choice]).join(" | ");
        }
    }
    match schema["type"].as_str() {
        Some("number" | "integer") => "number".into(),
        Some(same @ ("string" | "boolean" | "null")) => same.into(),
        Some("array") if schema.get("prefixItems").is_some() => {
            format!("[{}]", all(&schema["prefixItems"]).join(", "))
        }
        Some("array") => format!("Array<{}>", typescript(&schema["items"], named)),
        Some("object") => {
            let fields = schema["properties"].as_object().into_iter().flatten();
            let mut fields: Vec<String> = fields
                .map(|(name, schema)| format!("{name}: {}", typescript(schema, named)))
                .collect();
            if schema["additionalProperties"].is_object() {
                let of = typescript(&schema["additionalProperties"], named);
                fields.push(format!("[name: string]: {of}"));
            }
            match fields.is_empty() {
                true => "Record<string, never>".into(),
                false => format!("{{ {} }}", fields.join("; ")),
            }
        }
        _ => "unknown".into(),
    }
}
