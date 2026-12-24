//! What the time and the GPU memory of a model are spent on: `cargo run --release -p locus-engine --example load --
//! <model.glb>`. Run by hand; crates/cook/README.md holds results.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bevy::asset::{AssetPath, UntypedAssetId};
use bevy::gltf::{Gltf, GltfLoaderSettings, gltf};
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::renderer::RenderDevice;
use bevy::render::texture::GpuImage;
use bevy::render::{RenderApp, mesh::RenderMesh};
use locus_engine::{EnginePlugin, Screen};

fn time<T>(what: impl FnOnce() -> T) -> (T, f64) {
    let start = Instant::now();
    let made = what();
    (made, ms(start.elapsed()))
}

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

/// The steps of the loader that can be done by themselves, one after the other on one core.
fn steps(file: &Path) {
    let (bytes, read) = time(|| std::fs::read(file).expect("a file"));
    let (gltf, parse) = time(|| gltf::Gltf::from_slice(&bytes).expect("a glTF file"));
    let blob = gltf.blob.as_deref().unwrap_or_default();
    let ((), images) = time(|| {
        for image in gltf.images() {
            let gltf::image::Source::View { view, mime_type } = image.source() else {
                continue;
            };
            Image::from_buffer(
                &blob[view.offset()..][..view.length()],
                ImageType::MimeType(mime_type),
                CompressedImageFormats::all(),
                true,
                ImageSampler::Default,
                default(),
            )
            .expect("an image");
        }
    });
    println!("  read {read:.0} ms, parse {parse:.0} ms, decode the images {images:.0} ms");
}

fn load(app: &mut App, file: &Path) {
    app.update();
    let memory = |app: &App| {
        let device = app.sub_app(RenderApp).world().resource::<RenderDevice>();
        let report = device.wgpu_device().generate_allocator_report();
        report.expect("Vulkan").total_allocated_bytes
    };
    let before = memory(app);
    let start = Instant::now();
    let assets = app.world().resource::<AssetServer>().clone();
    let look: Handle<Gltf> = (assets.load_builder())
        .with_settings(|settings: &mut GltfLoaderSettings| settings.load_cameras = false)
        .load(AssetPath::from_path_buf(file.to_owned()));
    while !assets.is_loaded_with_dependencies(&look) {
        assert!(!assets.load_state(&look).is_failed(), "{}", file.display());
        std::thread::sleep(Duration::from_millis(1));
        app.update();
    }
    let loaded = ms(start.elapsed());
    let (mut slowest, mut quiet, mut shown) = (0.0_f64, 0, loaded);
    let count = |app: &App| {
        let world = app.sub_app(RenderApp).world();
        (
            world.resource::<RenderAssets<GpuImage>>().iter().count(),
            world.resource::<RenderAssets<RenderMesh>>().iter().count(),
        )
    };
    // Long enough for the memory that the copies went through to be given back.
    while quiet < 120 {
        let there = count(app);
        let frame = time(|| app.update()).1;
        slowest = slowest.max(frame);
        quiet = if count(app) == there { quiet + 1 } else { 0 };
        if quiet == 0 {
            shown = ms(start.elapsed());
        }
    }
    println!(
        "  loaded after {loaded:.0} ms, on the GPU after {shown:.0} ms, slowest frame {slowest:.0} ms"
    );
    let meshes = app.world().resource::<Assets<Mesh>>().iter();
    let ((), tangents) = time(|| {
        for (_, mesh) in meshes.filter(|(_, mesh)| mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT))
        {
            mesh.clone()
                .generate_tangents()
                .expect("a mesh that has them");
        }
    });
    println!("  of that, tangents {tangents:.0} ms if the file has none");
    let mut formats: BTreeMap<String, usize> = BTreeMap::new();
    let images = app.world().resource::<Assets<Image>>();
    for (id, image) in images.iter() {
        let path = assets.get_path(UntypedAssetId::from(id));
        if path.is_some_and(|path| path.path().starts_with("/")) {
            let format = image.texture_descriptor.format;
            let bytes = image.data.as_ref().map_or(0, Vec::len);
            *formats.entry(format!("{format:?}")).or_default() += bytes;
        }
    }
    println!(
        "  textures {formats:?}, the GPU's memory grew by {} MB",
        memory(app).saturating_sub(before) / 1_000_000
    );
}

fn main() {
    let mut app = App::new();
    app.add_plugins(EnginePlugin {
        screen: Screen::Headless,
    });
    locus_engine::finish(&mut app);
    for _ in 0..30 {
        app.update();
    }
    let file = PathBuf::from(std::env::args().nth(1).expect("a model's file"));
    println!("{}", file.display());
    steps(&file);
    load(&mut app, &file);
}
