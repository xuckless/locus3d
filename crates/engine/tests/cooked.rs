//! Models that the cooker has been at: they look the way it left them, and nothing else can tell.

mod common;
#[path = "common/model.rs"]
mod model;

use std::fs;
use std::io::Cursor;
use std::path::Path;

use bevy::image::{CompressedImageFormatSupport, CompressedImageFormats};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use common::Engine;
use image::{ImageFormat, RgbImage};
use locus_cook::{Did, Format, cook};
use locus_engine::script::Project;
use locus_protocol::Entity;
use model::{glb, put};
use serde_json::json;

const FILE: &str = "assets/yard.glb";

/// A leaning crate that falls on a floor and tumbles, both with a picture on them and as solid as they are seen.
fn yard() -> Vec<u8> {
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
            "images": [{"uri": "crate.png"}],
        }),
    )
}

/// Puts the picture beside the file, in one colour and as wide as it is high.
fn paint(project: &Path, size: u32) {
    let mut png = Cursor::new(Vec::new());
    let picture = RgbImage::from_pixel(size, size, image::Rgb([200, 90, 30]));
    picture.write_to(&mut png, ImageFormat::Png).unwrap();
    put(project, "crate.png", &png.into_inner());
}

/// An engine on a GPU that takes these textures, as far as the loader knows.
fn engine(project: &Path, formats: CompressedImageFormats) -> Engine {
    Engine::with(|app| {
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
        paint(dir.path(), 4);
        put(dir.path(), "yard.glb", &yard());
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

#[test]
fn a_new_picture_is_shown_and_cooked() {
    for (formats, shown) in [
        (CompressedImageFormats::NONE, RAW),
        (CompressedImageFormats::BC, COOKED),
    ] {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "yard.glb", &yard());
        paint(dir.path(), 4);
        let mut engine = engine(dir.path(), formats);
        engine.spawn(json!({"Name": "Yard", "Model": "yard.glb"}));
        for size in [4, 8] {
            paint(dir.path(), size);
            while picture(&engine) != Some((shown, size)) {
                engine.0.update();
            }
        }
    }
}
