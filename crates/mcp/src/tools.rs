//! The tools an agent sees: one a command, made from its schema, and the few that manage engines.

use std::sync::Arc;

use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use serde_json::Value;

use crate::command;
use crate::engine::{Engines, Life};

/// Tools that change nothing, neither in the engine nor on disk: clients may run them without asking.
const READ_ONLY: &[&str] = &[
    "status",
    "types",
    "scripts",
    "connections",
    "animations",
    "graphs",
    "behaviours",
    "questions",
    "models_made",
    "cells",
    "materials",
    "effects",
    "sounds",
    "query",
    "get",
    "pick",
    "look",
    "actions",
    "interface",
    "cast",
    "navmeshes",
    "path",
    "saved_games",
    "engine_list",
    "engine_log",
];

/// The one place the tool differs from the command: the server picks a file when the agent names none.
pub const SCREENSHOT: &str = "screenshot";

type Run = fn(&Engines, &JsonObject) -> Result<Value, String>;

/// The server's own tools: name, description, input schema and what they do. Add one as a row.
pub const ENGINE_TOOLS: &[(&str, &str, &str, Run)] = &[
    (
        "engine_list",
        "List the engine sockets found, whether each answers, and which one is in use.",
        r#"{"type":"object","properties":{}}"#,
        |engines, _| engines.list(),
    ),
    (
        "engine_connect",
        "Use the engine at this socket for the calls that follow.",
        r#"{"type":"object","properties":{"socket":{"type":"string"}},"required":["socket"]}"#,
        |engines, arguments| match arguments.get("socket") {
            Some(Value::String(socket)) => engines.connect(socket.as_ref()),
            _ => Err("expected `socket`: a path from engine_list".into()),
        },
    ),
    (
        "engine_start",
        "Start a headless engine, use it, and open a scene file if one is given. It ends when this server ends.",
        r#"{"type":"object","properties":{"scene":{"type":"string","description":"Scene file to open."}}}"#,
        |engines, arguments| match arguments.get("scene") {
            None | Some(Value::Null) => engines.start(None, Life::WithUs),
            Some(Value::String(scene)) => engines.start(Some(scene.as_ref()), Life::WithUs),
            Some(_) => Err("expected `scene`: a file path".into()),
        },
    ),
    (
        "engine_log",
        "Recent log lines (script errors among them) and status changes of the engines used, oldest first.",
        r#"{"type":"object","properties":{}}"#,
        |engines, _| Ok(engines.log()),
    ),
];

fn tool(name: &str, description: &str, schema: JsonObject) -> Tool {
    let tool = Tool::new(name.to_owned(), description.to_owned(), Arc::new(schema));
    if READ_ONLY.contains(&name) {
        tool.with_annotations(ToolAnnotations::new().read_only(true))
    } else {
        tool
    }
}

/// Every tool.
pub fn all() -> Vec<Tool> {
    let commands = command::all().into_iter().map(|mut described| {
        if described.name == SCREENSHOT {
            if let Some(Value::Array(required)) = described.input.get_mut("required") {
                required.retain(|field| field != "path");
            }
            described.description.push_str(
                " The picture comes back as an image; with no path it goes to a temporary file.",
            );
        }
        tool(&described.name, &described.description, described.input)
    });
    let own = ENGINE_TOOLS.iter().map(|(name, description, input, _)| {
        tool(
            name,
            description,
            serde_json::from_str(input).expect("a schema in the table"),
        )
    });
    commands.chain(own).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_names_are_tools() {
        let tools = all();
        for name in READ_ONLY {
            assert!(tools.iter().any(|tool| tool.name == *name), "{name}");
        }
    }
}
