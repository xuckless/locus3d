//! One that hears signals, with a script that writes down which came and with what.

use std::fs;

use locus_engine::script::Project;
use locus_protocol::Id;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::common::Engine;

pub struct Ear {
    id: Id,
    signals: &'static [&'static str],
    _dir: TempDir,
}

impl Ear {
    /// In a new scene, as its first entity.
    pub fn new(engine: &mut Engine, signals: &'static [&'static str]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let writes = |name: &&str| {
            format!(
                "export function {name}(self: Id, data: unknown, from: Id): void {{ set(self, \"Name\", `${{get(self, \"Name\")}} {name}:${{data ?? from}}`); }}\n"
            )
        };
        let hears: String = signals.iter().map(writes).collect();
        let hears = format!(
            "import {{ get, set, type Id }} from \"locus\";\nexport function tick(): void {{}}\n{hears}"
        );
        fs::create_dir_all(dir.path().join("scripts")).unwrap();
        fs::write(dir.path().join("scripts/ear.ts"), hears).unwrap();
        engine.0.insert_resource(Project(dir.path().into()));
        engine.call(json!({"do": "new_scene"}));
        let id = engine.spawn(json!({"Name": "-", "Script": {"file": "scripts/ear.ts"}}));
        let _dir = dir;
        Self { id, signals, _dir }
    }

    /// For those that it hears.
    pub fn connections(&self) -> Value {
        let row = |name: &&str| json!({"signal": name, "target": self.id, "function": name});
        self.signals.iter().map(row).collect()
    }

    /// Each signal so far, with its data, or without any who it is from.
    pub fn heard(&self, engine: &mut Engine) -> String {
        let name = engine.get(self.id).components["Name"].clone();
        name.as_str().unwrap()[1..].trim().into()
    }
}
