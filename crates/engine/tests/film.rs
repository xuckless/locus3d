//! The `film` command: the files that it writes, against what other commands say.

mod common;
#[path = "common/model.rs"]
mod model;
#[path = "common/puppet.rs"]
mod puppet;

use std::fs;
use std::path::{Path, PathBuf};

use bevy::math::{Mat4, Vec3};
use common::Engine;
use locus_engine::script::Project;
use locus_protocol::{CommandError, Id, Mode};
use serde_json::{Value, json};
use tempfile::TempDir;

/// Goes and turns by the action "move".
const WALKER: &str = r#"
import { get, set, value, type Id } from "locus";
export function tick(mine: Id[]): void {
  const [right, ahead] = value("move") as [number, number];
  for (const id of mine) {
    const [x, y, z] = get(id, "Transform")!.translation;
    const rotation: [number, number, number, number] = ahead < 0 ? [0, 1, 0, 0] : [0, 0, 0, 1];
    set(id, "Transform", { translation: [x + right / 60, y, z - ahead / 60], rotation });
  }
}
"#;

/// Where a green block is.
const INSIDE: [f32; 3] = [5.0, 1.5, 0.0];

struct Stage {
    engine: Engine,
    /// The entity that walks, above the puppet.
    walker: Id,
    dir: TempDir,
}

impl Stage {
    /// A puppet at x = 5 that walks, paused, before a wall and under a lamp.
    fn new(mut engine: Engine) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (json, bin) = puppet::puppet();
        model::put(dir.path(), "puppet.glb", &model::pack(&json, &bin));
        fs::create_dir(dir.path().join("scripts")).unwrap();
        fs::write(dir.path().join("scripts/walker.ts"), WALKER).unwrap();
        let input =
            json!({"contexts": [{"name": "all", "actions": [{"name": "move", "kind": "axis2"}]}]});
        fs::write(dir.path().join("input.json"), input.to_string()).unwrap();
        engine.0.insert_resource(Project(dir.path().into()));
        engine.call(json!({"do": "new_scene"}));
        let walker = engine.spawn(json!({"Name": "Walker", "Script": {"file": "scripts/walker.ts"}, "Transform": {"translation": [5, 0, 0]}}));
        engine
            .call(json!({"do": "spawn", "components": {"Model": "puppet.glb"}, "parent": walker}));
        engine.spawn(json!({"Shape": {"Cuboid": {"size": [0.2, 9, 20]}}, "Transform": {"translation": [2, 0, 0]}}));
        // Inside the puppet, so that only those see it who do not see the puppet.
        let green = json!({"Srgba": {"red": 0, "green": 1, "blue": 0, "alpha": 1}});
        engine.spawn(json!({"Shape": {"Cuboid": {"size": [0.3, 0.3, 0.3]}}, "Surface": {"base_color": green}, "Transform": {"translation": INSIDE}}));
        engine.spawn(json!({"DirectionalLight": {"shadow_maps_enabled": true}, "Transform": {"rotation": [-0.4, 0.4, 0.2, 0.8]}}));
        engine.enter(Mode::Paused);
        Self {
            engine,
            walker,
            dir,
        }
    }

    fn film(&mut self, more: Value) -> PathBuf {
        let path = self.dir.path().join("film");
        self.engine.call(self.order(&path, more));
        path
    }

    fn order(&self, path: &Path, more: Value) -> Value {
        let mut film = json!({"do": "film", "id": self.walker, "path": path, "ticks": 12});
        let more = more.as_object().unwrap().clone();
        film.as_object_mut().unwrap().extend(more);
        film
    }
}

fn read(film: &Path, name: &str) -> Value {
    serde_json::from_slice(&fs::read(film.join(name)).unwrap()).unwrap()
}

fn place(numbers: &Value) -> Vec3 {
    let [x, y, z] = [0, 1, 2].map(|at| numbers[at].as_f64().unwrap() as f32);
    Vec3::new(x, y, z)
}

/// Of a picture of 160 by 120, by a place in clip space.
fn pixel_of(at: Vec3) -> [u32; 2] {
    [(at.x + 1.0) * 80.0, (1.0 - at.y) * 60.0].map(|at| at as u32)
}

/// Half of it ahead, and then back.
fn to_and_fro() -> Value {
    json!([{"ticks": 6, "actions": {"move": [0, 1]}}, {"ticks": 3, "actions": {"move": [0, -1]}}])
}

#[test]
fn bones_are_told_for_every_tick() {
    let mut stage = Stage::new(Engine::new());
    stage.engine.call(json!({"do": "step", "ticks": 2}));
    let film = stage.film(json!({"views": [], "with": to_and_fro()}));
    let [few, all] = ["film.json", "bones.json"].map(|name| read(&film, name));
    let ticks = |film: &Value| -> Vec<u64> {
        let frames = film["frames"].as_array().unwrap().iter();
        frames
            .map(|frame| frame["tick"].as_u64().unwrap())
            .collect()
    };
    assert_eq!(ticks(&few), [6, 10, 14]);
    assert_eq!(ticks(&all), (3..=14).collect::<Vec<u64>>());
    assert_eq!(few["frames"][1], all["frames"][7]);
    assert_eq!((&few["version"], &few["hz"]), (&json!(1), &json!(60.0)));
    let bones = json!([
        {"name": "Root", "parent": null},
        {"name": "Hips", "parent": 0},
        {"name": "Head", "parent": 1},
        {"name": "Hat", "parent": 2},
    ]);
    assert_eq!((&few["bones"], &all["bones"]), (&bones, &bones));
    // Six ticks ahead, three back, and then it is let go.
    let steps = [1, 2, 3, 4, 5, 6, 5, 4, 3, 3, 3, 3];
    for (frame, steps) in all["frames"].as_array().unwrap().iter().zip(steps) {
        let at = Vec3::new(5.0, 0.0, -steps as f32 / 60.0);
        for (numbers, up) in [
            (&frame["root"], 0.0),
            (&frame["bones"][0], 0.0),
            (&frame["bones"][3], 3.0),
        ] {
            let far = place(numbers).distance(at + Vec3::Y * up);
            assert!(far < 1e-4, "{numbers} at tick {}", frame["tick"]);
        }
    }
    let end = stage.engine.get(stage.walker).components["Transform"]["translation"].clone();
    assert!(place(&end).distance(place(&all["frames"][11]["root"])) < 1e-4);
    assert_eq!(stage.engine.status().mode, Mode::Paused);
}

#[test]
fn what_makes_no_film_is_refused() {
    let mut stage = Stage::new(Engine::new());
    let rows = [
        (json!({"ticks": 0, "views": []}), "a film is of 1 to"),
        (json!({"every": 13}), "`every`"),
        (json!({"every": 0, "views": []}), "`every`"),
        (json!({"views": [], "size": [8, 8]}), "`size`"),
        (
            json!({"views": [], "with": [{"ticks": 13}]}),
            "`with` is of 13",
        ),
        (
            json!({"views": [], "with": [{"ticks": 2, "actions": {"fly": 1}}]}),
            "fly",
        ),
        (json!({"id": 77, "views": []}), "no entity 77"),
        (
            json!({"ticks": 2000, "every": 1, "size": [1920, 1080]}),
            "at most 64 pictures",
        ),
        // This engine has no GPU.
        (json!({}), "`views` []"),
    ];
    for (more, why) in rows {
        let path = stage.dir.path().join("none");
        let error: CommandError = stage.engine.refused(stage.order(&path, more.clone()));
        assert!(error.to_string().contains(why), "{more}: {error}");
        assert!(!path.exists(), "{more}");
        assert_eq!(stage.engine.status().tick, 0, "{more}");
    }
}

#[test]
fn pictures_show_the_figure_alone_where_its_bones_are() {
    let mut stage = Stage::new(Engine::with_gpu());
    let views = json!(["side", "front", "top", {"eye": [15, 3, 1], "at": [5, 1.5, 0]}]);
    let old = stage.dir.path().join("film/side/0007.png");
    fs::create_dir_all(old.parent().unwrap()).unwrap();
    fs::write(&old, "of an earlier film").unwrap();
    let film = stage.film(json!({"views": views, "size": [160, 120], "with": to_and_fro()}));
    assert!(!old.exists());
    let told = read(&film, "film.json");
    let views = told["views"].as_array().unwrap();
    let names: Vec<&str> = views.iter().map(|v| v["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["side", "front", "top", "view_3"]);
    for view in views {
        let name = view["name"].as_str().unwrap();
        let matrix: [f32; 16] = serde_json::from_value(view["clip_from_world"].clone()).unwrap();
        let matrix = Mat4::from_cols_array(&matrix);
        let scene = image::open(film.join(name).join("scene.png"))
            .unwrap()
            .to_rgb8();
        assert_eq!(scene.dimensions(), (160, 120), "{name}");
        let block = matrix.project_point3(INSIDE.into());
        let pixel = pixel_of(block);
        let color = scene.get_pixel(pixel[0], pixel[1]).0;
        assert!(
            color[1] > 2 * color[0].max(color[2]),
            "{name}: {color:?} at {pixel:?}"
        );
        // The blue ball is not in the scene without the figure.
        let is_blue = |p: &image::Rgb<u8>| p[2] > 60 && p[0] < p[2] / 3 && p[1] < p[2] / 3;
        assert!(!scene.pixels().any(is_blue), "{name}");
        for (index, frame) in told["frames"].as_array().unwrap().iter().enumerate() {
            let picture = image::open(film.join(name).join(format!("{index:04}.png")));
            let picture = picture.unwrap().to_rgba8();
            assert_eq!(picture.dimensions(), (160, 120), "{name}");
            // Nothing else is on it, not the wall and not the sky.
            for (x, y) in [(0, 0), (159, 0), (0, 119), (159, 119)] {
                assert_eq!(picture.get_pixel(x, y).0, [0; 4], "{name} {index}");
            }
            // The middle of each ball is at its bone.
            for (bone, own) in [(1, 0), (2, 2)] {
                let at = matrix.project_point3(place(&frame["bones"][bone]));
                assert!((0.0..=1.0).contains(&at.z), "{name}: {at}");
                let pixel = pixel_of(at);
                let color = picture.get_pixel(pixel[0], pixel[1]).0;
                // From above the upper one hides the other.
                let own = if name == "top" { 2 } else { own };
                assert_eq!(color[3], 255, "{name} {index} {bone}: {pixel:?}");
                assert!(
                    color[own] > 2 * color[2 - own],
                    "{name} {index} {bone}: {color:?}"
                );
            }
        }
    }
    assert_eq!(stage.engine.status().mode, Mode::Paused);
}
