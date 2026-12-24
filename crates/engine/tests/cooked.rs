//! Models that the cooker has been at: they look the way it left them, and nothing else can tell.

mod common;
#[path = "common/model.rs"]
mod model;
#[path = "common/puppet.rs"]
mod puppet;

use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::sync::{Arc, Mutex};

use bevy::asset::io::{
    AssetReader, AssetReaderError, AssetSourceBuilder, AssetSourceId, PathStream, Reader, VecReader,
};
use bevy::camera::visibility::RenderLayers;
use bevy::gizmos::transform_gizmo::TransformGizmoCamera;
use bevy::image::{CompressedImageFormatSupport, CompressedImageFormats};
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::tasks::futures_lite::future::yield_now;
use common::Engine;
use image::{ImageFormat, RgbImage};
use locus_cook::{Did, Format, cook};
use locus_engine::Screen;
use locus_engine::bones::Skin;
use locus_engine::levels::Far;
use locus_engine::script::Project;
use locus_protocol::{Entity, Reply};
use model::{glb, put};
use serde_json::json;

const FILE: &str = "assets/yard.glb";

/// A leaning crate that falls on a floor and tumbles, both with a picture on them and as solid as they are seen.
fn yard(picture: &str) -> Vec<u8> {
    let cube = json!({"attributes": {"POSITION": 0}, "indices": 1, "material": 0});
    glb(
        json!([
            {"name": "Crate", "mesh": 0, "translation": [4, 4, 1], "rotation": [0.36, 0.48, 0, 0.8], "extras": {"locus": {"RigidBody": "Dynamic", "Solid": "AsSeen"}}},
            {"name": "Floor", "mesh": 0, "translation": [0, -1, 0], "scale": [20, 1, 20], "extras": {"locus": {"RigidBody": "Static", "Solid": "AsSeen"}}},
        ]),
        json!({
            "meshes": [{"primitives": [cube]}],
            "materials": [{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}],
            "textures": [{"source": 0}],
            "images": [{"uri": picture}],
        }),
    )
}

/// Puts a picture beside the file, in one colour and as wide as it is high.
fn paint(project: &Path, name: &str, size: u32) {
    let mut png = Cursor::new(Vec::new());
    let picture = RgbImage::from_pixel(size, size, image::Rgb([200, 90, 30]));
    picture.write_to(&mut png, ImageFormat::Png).unwrap();
    put(project, name, &png.into_inner());
}

/// An engine on a GPU that takes these textures, as far as the loader knows.
fn engine(project: &Path, formats: CompressedImageFormats) -> Engine {
    engine_over(App::new(), project, formats)
}

fn engine_over(app: App, project: &Path, formats: CompressedImageFormats) -> Engine {
    Engine::over(app, |app| {
        app.insert_resource(Project(project.into()))
            .insert_resource(CompressedImageFormatSupport(formats));
    })
}

/// The format of the crate's picture, and its width.
fn picture(engine: &Engine) -> Option<(TextureFormat, u32)> {
    let images = engine.0.world().resource::<Assets<Image>>().iter();
    let mut pictures = images.map(|(_, image)| (image.texture_descriptor.format, image.width()));
    // The view is an image too, and as wide as a screen.
    pictures.find(|(_, width)| [4, 8].contains(width))
}

const RAW: TextureFormat = TextureFormat::Rgba8UnormSrgb;
const COOKED: TextureFormat = TextureFormat::Bc7RgbaUnormSrgb;

#[test]
fn a_playtest_is_the_same_with_and_without_cooked_files() {
    #[derive(Debug)]
    enum Kitchen {
        Closed,
        /// The file had been cooked before.
        Served,
        /// It is cooked while the game is held in the middle.
        Busy,
        /// What had been cooked is no glTF file any more.
        Spoilt,
    }
    let mut results: Vec<Vec<Entity>> = Vec::new();
    for (kitchen, first, last) in [
        (Kitchen::Closed, RAW, RAW),
        (Kitchen::Served, COOKED, COOKED),
        (Kitchen::Busy, RAW, COOKED),
        (Kitchen::Spoilt, RAW, RAW),
    ] {
        let dir = tempfile::tempdir().unwrap();
        paint(dir.path(), "crate.png", 4);
        put(dir.path(), "yard.glb", &yard("crate.png"));
        if let Kitchen::Served | Kitchen::Spoilt = kitchen {
            let Did::Cooked { cooked, .. } = cook(dir.path(), FILE, Format::Bc7).did else {
                panic!("it can be cooked");
            };
            if let Kitchen::Spoilt = kitchen {
                fs::write(dir.path().join(cooked), "spoilt").unwrap();
            }
        }
        let formats = match kitchen {
            Kitchen::Closed => CompressedImageFormats::NONE,
            _ => CompressedImageFormats::BC,
        };
        let mut engine = engine(dir.path(), formats);
        engine.spawn(json!({"Name": "Yard", "Model": "yard.glb"}));
        engine.call(json!({"do": "pause"}));
        engine.call(json!({"do": "step", "ticks": 50}));
        if !matches!(kitchen, Kitchen::Busy) {
            assert_eq!(picture(&engine), Some((first, 4)), "{kitchen:?}");
        }
        while picture(&engine) != Some((last, 4)) {
            engine.0.update();
        }
        engine.call(json!({"do": "step", "ticks": 100}));
        assert_eq!(picture(&engine), Some((last, 4)), "{kitchen:?}");
        results.push(engine.scene());
    }
    let [plain, cooked @ ..] = &results[..] else {
        panic!("four of them");
    };
    for cooked in cooked {
        assert_eq!(json!(plain), json!(cooked));
    }
}

/// Files as they are read for the engine. One reading is held back once it has the file's bytes.
struct Library {
    /// The end of the file's path, and which of its readings.
    held: (&'static str, usize),
    desk: Arc<Mutex<Desk>>,
}

#[derive(Default)]
struct Desk {
    /// How often the file was read.
    readings: usize,
    may_go: bool,
}

impl AssetReader for Library {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        let bytes = fs::read(path)?;
        let is_held = path.ends_with(self.held.0) && {
            let mut desk = self.desk.lock().unwrap();
            desk.readings += 1;
            desk.readings == self.held.1
        };
        while is_held && !self.desk.lock().unwrap().may_go {
            yield_now().await;
        }
        Ok(VecReader::new(bytes))
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        Err::<VecReader, _>(AssetReaderError::NotFound(path.into()))
    }

    async fn read_directory<'a>(
        &'a self,
        path: &'a Path,
    ) -> Result<Box<PathStream>, AssetReaderError> {
        Err(AssetReaderError::NotFound(path.into()))
    }

    async fn is_directory<'a>(&'a self, _: &'a Path) -> Result<bool, AssetReaderError> {
        Ok(false)
    }
}

/// Bevy does not order the loads of one file: the older could end last, and the old version stay for good.
#[test]
fn a_file_that_changes_while_it_is_loaded_is_shown_as_it_is_then() {
    let (picture_beside, model) = ("crate.png", "yard.glb");
    let rows = [
        // The first load is still under way.
        (CompressedImageFormats::NONE, RAW, picture_beside, 1),
        (CompressedImageFormats::NONE, RAW, model, 1),
        // It is loaded again after a change, and changes once more.
        (CompressedImageFormats::NONE, RAW, picture_beside, 2),
        (CompressedImageFormats::NONE, RAW, model, 2),
        // It is loaded as it is cooked.
        (CompressedImageFormats::BC, COOKED, model, 2),
    ];
    for (formats, shown, held, reading) in rows {
        let row = format!("{shown:?}: reading {reading} of {held}");
        let dir = tempfile::tempdir().unwrap();
        // The model shows another picture in each version, if it is what changes.
        let change = |size| {
            let picture = match held == model {
                true => format!("crate{size}.png"),
                false => picture_beside.into(),
            };
            paint(dir.path(), &picture, size);
            put(dir.path(), model, &yard(&picture));
        };
        change(4);
        let desk = Arc::new(Mutex::new(Desk::default()));
        let library = desk.clone();
        let mut app = App::new();
        app.register_asset_source(
            AssetSourceId::Default,
            AssetSourceBuilder::new(move || {
                Box::new(Library {
                    held: (held, reading),
                    desk: library.clone(),
                })
            }),
        );
        let mut engine = engine_over(app, dir.path(), formats);
        engine.spawn(json!({"Name": "Yard", "Model": model}));
        if reading == 2 && shown == RAW {
            while picture(&engine) != Some((RAW, 4)) {
                engine.0.update();
            }
            change(5);
        }
        while desk.lock().unwrap().readings < reading {
            engine.0.update();
        }
        change(8);
        // More than enough to see the change, and to load it if nothing holds that back.
        for _ in 0..500 {
            engine.0.update();
        }
        assert_eq!(desk.lock().unwrap().readings, reading, "{row}");
        desk.lock().unwrap().may_go = true;
        while picture(&engine) != Some((shown, 8)) {
            engine.0.update();
        }
    }
}

#[test]
fn nothing_waits_for_a_broken_picture() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "yard.glb", &yard("crate.png"));
    paint(dir.path(), "crate.png", 4);
    let mut engine = engine(dir.path(), CompressedImageFormats::NONE);
    engine.spawn(json!({"Name": "Yard", "Model": "yard.glb"}));
    engine.call(json!({"do": "pause"}));
    put(dir.path(), "crate.png", b"no picture");
    // Seen before each of them.
    for _ in 0..3 {
        engine.call(json!({"do": "step", "ticks": 1}));
    }
    paint(dir.path(), "crate.png", 8);
    while picture(&engine) != Some((RAW, 8)) {
        engine.0.update();
    }
}

#[test]
fn a_new_picture_is_shown_and_cooked() {
    for (formats, shown) in [
        (CompressedImageFormats::NONE, RAW),
        (CompressedImageFormats::BC, COOKED),
    ] {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "yard.glb", &yard("crate.png"));
        paint(dir.path(), "crate.png", 4);
        let mut engine = engine(dir.path(), formats);
        engine.spawn(json!({"Name": "Yard", "Model": "yard.glb"}));
        for size in [4, 8] {
            paint(dir.path(), "crate.png", size);
            while picture(&engine) != Some((shown, size)) {
                engine.0.update();
            }
        }
    }
}

/// The triangles of all that a camera can see, the least first.
fn drawn(engine: &mut Engine) -> Vec<usize> {
    engine.0.update();
    let world = engine.0.world_mut();
    let mut parts = world.query::<(&Mesh3d, &InheritedVisibility, Option<&RenderLayers>)>();
    let meshes = world.resource::<Assets<Mesh>>();
    let seen = parts.iter(world).filter(|(_, visible, layers)| {
        visible.get() && layers.is_none_or(|layers| layers.intersects(&RenderLayers::default()))
    });
    let count = |mesh: &Mesh3d| Some(meshes.get(mesh)?.indices()?.len() / 3);
    let mut all: Vec<usize> = seen.filter_map(|(mesh, ..)| count(mesh)).collect();
    all.sort_unstable();
    all
}

#[test]
fn a_figure_is_one_mesh_far_away_and_only_for_the_eye() {
    let dir = tempfile::tempdir().unwrap();
    let (json, bin) = puppet::puppet();
    put(dir.path(), "puppet.glb", &model::pack(&json, &bin));
    let cooked = cook(dir.path(), "assets/puppet.glb", Format::Bc7).did;
    assert!(matches!(cooked, Did::Cooked { .. }), "{cooked:?}");
    let mut engine = Engine::with(|app| {
        app.insert_resource(Project(dir.path().into()))
            .insert_resource(CompressedImageFormatSupport(CompressedImageFormats::BC))
            .insert_resource(Screen::Editor);
    });
    engine.call(json!({"do": "new_scene"}));
    let puppet =
        engine.spawn(json!({"Model": "puppet.glb", "Solid": "AsSeen", "RigidBody": "Static"}));
    // Waits for the model.
    let ask = json!({"do": "cast", "from": [0, 9, 0], "direction": [0, -1, 0]});
    let step_back = |engine: &mut Engine, far: f32| {
        let world = engine.0.world_mut();
        let mut eyes = world.query_filtered::<&mut Transform, With<TransformGizmoCamera>>();
        *eyes.single_mut(world).unwrap() = Transform::from_xyz(0.0, 1.5, far);
    };
    engine.call(ask.clone());
    step_back(&mut engine, 2.0);
    assert_eq!(drawn(&mut engine), [puppet::TRIANGLES; 2]);
    let near = [
        json!(engine.call(ask.clone())),
        json!(engine.call(json!({"do": "query"}))),
    ];

    step_back(&mut engine, 20.0);
    let [below, above] = drawn(&mut engine)[..] else {
        panic!("still the two");
    };
    assert!(above < puppet::TRIANGLES, "{below}, {above}");
    step_back(&mut engine, 500.0);
    let one = drawn(&mut engine);
    assert!(matches!(one[..], [..=3000]), "{one:?}");
    let far = [
        json!(engine.call(ask)),
        json!(engine.call(json!({"do": "query"}))),
    ];
    assert_eq!(near, far);

    // Without the upper ball the one for both is wrong.
    let Reply::Entities(all) = engine.call(json!({"do": "query", "with": ["Name"]})) else {
        panic!("entities");
    };
    let above = all
        .iter()
        .find(|entity| entity.name.as_deref() == Some("Above"))
        .unwrap()
        .id;
    engine.call(json!({"do": "insert", "id": above, "components": {"Visibility": "Hidden"}}));
    engine.0.update();
    let [below] = drawn(&mut engine)[..] else {
        panic!("the lower ball alone");
    };
    assert!(below < 1000, "{below}");
    engine.call(json!({"do": "undo"}));
    engine.0.update();
    assert_eq!(drawn(&mut engine), one);
    step_back(&mut engine, 2.0);
    assert_eq!(drawn(&mut engine), [puppet::TRIANGLES; 2]);
    engine.call(json!({"do": "despawn", "id": puppet}));
    assert_eq!(drawn(&mut engine), [0_usize; 0]);
}

#[test]
fn a_figure_that_is_cooked_while_it_is_shown_keeps_its_shape() {
    let dir = tempfile::tempdir().unwrap();
    let (json, bin) = puppet::puppet();
    put(dir.path(), "puppet.glb", &model::pack(&json, &bin));
    let mut engine = engine(dir.path(), CompressedImageFormats::BC);
    engine.spawn(json!({"Model": "puppet.glb"}));
    // One that is cooked has a mesh for when it is far away.
    let mut is_cooked = false;
    while !is_cooked {
        engine.0.update();
        let world = engine.0.world_mut();
        is_cooked = world.query::<&Far>().iter(world).next().is_some();
        let mut skins = world.query::<(&Skin, &SkinnedMesh)>();
        let binds = world.resource::<Assets<SkinnedMeshInverseBindposes>>();
        for (skin, own) in skins.iter(world) {
            let binds = binds.get(&own.inverse_bindposes).unwrap();
            assert_eq!(skin.bones.len(), binds.len());
            assert!(skin.bones.iter().all(Option::is_some));
        }
    }
}
