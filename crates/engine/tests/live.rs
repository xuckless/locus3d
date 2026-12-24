//! Nodes of a model that another program shows elsewhere than the model's file has them.

mod common;
#[path = "common/model.rs"]
mod model;

use common::Engine;
use locus_engine::script::Project;
use locus_protocol::{Id, Mode, Reply};
use model::{glb, put};
use serde_json::{Value, json};
use tempfile::TempDir;

/// A slab that stands, one that slides and one that falls, all five up, with a lamp on the first.
fn nodes(height: f32) -> Value {
    let slab = |name: &str, x: f32, body: &str| {
        json!({"name": name, "mesh": 0, "translation": [x, height, 0],
            "extras": {"locus": {"RigidBody": body, "Solid": "AsSeen"}}})
    };
    let mut slabs = [
        slab("Stands", 10.0, "Static"),
        slab("Slides", 20.0, "Kinematic"),
        slab("Falls", 30.0, "Dynamic"),
    ];
    slabs[0]["children"] = json!([3]);
    let [stands, slides, falls] = slabs;
    json!([stands, slides, falls, {"name": "Lamp", "translation": [0, 2, 0]}])
}

struct Yard {
    engine: Engine,
    dir: TempDir,
    ids: [Id; 4],
}

const NAMES: [&str; 4] = ["Stands", "Slides", "Falls", "Lamp"];

fn yard() -> Yard {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "yard.glb", &glb(nodes(5.0), json!({})));
    let mut engine = Engine::new();
    engine.0.insert_resource(Project(dir.path().into()));
    engine.spawn(json!({"Name": "Yard", "Model": "yard.glb"}));
    let scene = engine.scene();
    let id = |name: &str| {
        let found = scene.iter().find(|one| one.name.as_deref() == Some(name));
        found.unwrap_or_else(|| panic!("{name}")).id
    };
    let ids = NAMES.map(id);
    Yard { engine, dir, ids }
}

impl Yard {
    /// Shows these at another height, as another program does.
    fn live(&mut self, heights: &[(&str, f32)]) {
        let place = |(name, height): &(&str, f32)| {
            let x = NAMES.iter().position(|one| one == name).unwrap_or(9) as f32 * 10.0 + 10.0;
            let x = if *name == "Lamp" { 0.0 } else { x };
            let place = json!({"translation": [x, height, 0], "rotation": [0, 0, 0, 1], "scale": [1, 1, 1]});
            ((*name).to_owned(), place)
        };
        let nodes: serde_json::Map<String, Value> = heights.iter().map(place).collect();
        self.engine
            .call(json!({"do": "live", "model": "yard.glb", "nodes": nodes}));
    }

    fn heights(&mut self) -> [f64; 4] {
        self.ids.map(|id| {
            let place = &self.engine.get(id).components["Transform"]["translation"];
            place[1].as_f64().unwrap()
        })
    }

    /// The highest that a line down meets at `x` of the file, which looks the other way.
    fn top(&mut self, x: f32) -> f32 {
        let cast = json!({"do": "cast", "from": [-x, 50, 0], "direction": [0, -1, 0]});
        match self.engine.call(cast) {
            Reply::Hit(Some(hit)) => hit.point[1],
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn nodes_are_shown_elsewhere_and_it_is_no_edit() {
    let mut yard = yard();
    let world = yard.dir.path().join("world.bsn");
    yard.engine.call(json!({"do": "save", "path": world}));
    let text = std::fs::read_to_string(&world).unwrap();
    let before = yard.engine.status();

    yard.live(&[("Stands", 7.0), ("Lamp", 3.0), ("Nobody", 1.0)]);
    assert_eq!(yard.heights(), [7.0, 5.0, 5.0, 3.0]);
    assert_eq!(yard.top(10.0), 8.0, "a line meets it there");
    let after = yard.engine.status();
    assert!(after.revision > before.revision, "clients look again");
    assert_eq!(
        (after.unsaved, after.can_undo),
        (before.unsaved, before.can_undo)
    );
    assert_eq!(yard.engine.get(yard.ids[0]).changed, Vec::<String>::new());
    yard.live(&[("Stands", 7.0), ("Lamp", 3.0)]);
    assert_eq!(yard.engine.status().revision, after.revision, "nothing new");

    yard.live(&[("Stands", 6.0)]);
    assert_eq!(yard.heights(), [6.0, 5.0, 5.0, 2.0], "the lamp is back");
    yard.engine.call(json!({"do": "save"}));
    assert_eq!(std::fs::read_to_string(&world).unwrap(), text);
    yard.live(&[]);
    assert_eq!(yard.heights(), [5.0, 5.0, 5.0, 2.0], "as in the file");

    // Another that comes to stand in the scene meanwhile has it too.
    yard.live(&[("Slides", 9.0)]);
    yard.engine.spawn(json!({"Model": "yard.glb"}));
    let slides = yard.engine.scene().into_iter();
    let slides: Vec<Value> = slides
        .filter(|one| one.name.as_deref() == Some("Slides"))
        .map(|one| yard.engine.get(one.id).components["Transform"]["translation"][1].clone())
        .collect();
    assert_eq!(slides, [json!(9.0), json!(9.0)]);
}

#[test]
fn what_the_scene_places_itself_stays() {
    let mut yard = yard();
    let stands = yard.ids[0];
    yard.live(&[("Stands", 7.0)]);
    yard.engine
        .call(json!({"do": "set", "id": stands, "component": "Transform", "path": "translation.y", "value": 20}));
    yard.live(&[("Stands", 8.0)]);
    assert_eq!(yard.heights()[0], 20.0);
    yard.engine.call(json!({"do": "undo"}));
    assert_eq!(
        yard.heights()[0],
        8.0,
        "without the edit it is where it is shown"
    );
}

#[test]
fn the_next_version_of_the_file_takes_over() {
    let mut yard = yard();
    yard.live(&[("Stands", 7.0), ("Slides", 7.5)]);
    put(yard.dir.path(), "yard.glb", &glb(nodes(7.0), json!({})));
    yard.engine.0.update();
    assert_eq!(yard.heights(), [7.0, 7.0, 7.0, 2.0]);
    yard.live(&[("Slides", 1.0)]);
    yard.live(&[]);
    assert_eq!(yard.heights(), [7.0, 7.0, 7.0, 2.0], "of the new file");
}

#[test]
fn a_running_game_shows_it_but_for_what_it_moves_itself() {
    let mut yard = yard();
    yard.live(&[("Stands", 6.0)]);
    yard.engine.enter(Mode::Paused);
    yard.live(&[("Stands", 7.0), ("Slides", 8.0), ("Falls", 40.0)]);
    assert_eq!(yard.heights(), [7.0, 8.0, 5.0, 2.0], "not what falls");
    yard.engine.call(json!({"do": "step", "ticks": 30}));
    let [stands, slides, falls, _] = yard.heights();
    assert_eq!((stands, slides), (7.0, 8.0));
    assert!(falls < 5.0, "{falls}");
    assert!(
        (yard.top(10.0) - 8.0).abs() < 0.001,
        "its body is there too"
    );
    assert!((yard.top(20.0) - 9.0).abs() < 0.001);

    let slides = yard.ids[1];
    yard.engine
        .call(json!({"do": "set", "id": slides, "component": "Transform", "path": "translation.y", "value": 12}));
    yard.live(&[("Slides", 3.0)]);
    assert_eq!(yard.heights()[1], 12.0, "the game has moved it");
    yard.live(&[("Slides", 3.0), ("Falls", 9.0)]);
    yard.engine.call(json!({"do": "stop"}));
    assert_eq!(
        yard.heights(),
        [5.0, 3.0, 9.0, 2.0],
        "in the scene all are shown"
    );
}

#[test]
fn one_in_a_scene_that_stands_in_another_moves_along() {
    let mut yard = yard();
    let world = yard.dir.path().join("world.bsn");
    yard.engine.call(json!({"do": "save", "path": world}));
    yard.engine.call(json!({"do": "new_scene"}));
    yard.engine.spawn(json!({"Instance": "world.bsn"}));
    let height = |yard: &mut Yard| {
        let scene = yard.engine.scene();
        let one = scene
            .iter()
            .find(|one| one.name.as_deref() == Some("Stands"));
        let id = one.unwrap().id;
        yard.engine.get(id).components["Transform"]["translation"][1].clone()
    };
    yard.live(&[("Stands", 7.0)]);
    assert_eq!(height(&mut yard), 7.0);
    yard.live(&[]);
    assert_eq!(height(&mut yard), 5.0);
}
