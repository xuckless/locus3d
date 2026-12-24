//! Models as the cooker leaves them (`locus_cook`): the loader takes the cooked version of a file where there is one, and the
//! file itself where there is none. That is then cooked in the background and takes its place between two frames. Only
//! pictures wait for it, and nothing but how fast and how smoothly a model is shown depends on it.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use bevy::asset::io::Reader;
use bevy::asset::{AssetLoader, LoadContext};
use bevy::gltf::extensions::GltfExtensionHandlers;
use bevy::gltf::{
    DefaultGltfImageSampler, Gltf, GltfError, GltfLoader, GltfLoaderSettings, GltfPlugin,
};
use bevy::image::{CompressedImageFormatSupport, CompressedImageFormats};
use bevy::mesh::{MeshVertexAttribute, VertexFormat};
use bevy::prelude::*;
use locus_cook::{Did, Format, Report, Source};

use crate::model;
use crate::preview::Drawing;
use crate::script::Project;

/// Which cooked textures a GPU can take, the better ones first.
const FORMATS: [(CompressedImageFormats, Format); 2] = [
    (CompressedImageFormats::BC, Format::Bc7),
    (CompressedImageFormats::ASTC_LDR, Format::Astc),
];

/// How the pictures for a GPU are to be cooked, if it takes any cooked ones.
pub fn format(support: CompressedImageFormats) -> Option<Format> {
    let mut formats = FORMATS.iter();
    formats
        .find(|(needs, _)| support.contains(*needs))
        .map(|(_, format)| *format)
}

/// What a GPU must be able to take for pictures that are cooked in this way.
pub fn needed(format: Format) -> CompressedImageFormats {
    let mut formats = FORMATS.iter();
    let found = formats.find(|(_, of)| *of == format);
    found.expect("every format is in the table").0
}

/// How much each corner of a cloth is held, from 0 to 1: `_PIN` in the file.
pub const MASK: MeshVertexAttribute =
    MeshVertexAttribute::new("Vertex_Pin", 0x9e3779b97f4a7c15, VertexFormat::Float32);

/// Stands in for Bevy's own plugin, with a loader that knows of cooked files.
pub struct CookedPlugin;

impl Plugin for CookedPlugin {
    fn build(&self, app: &mut App) {
        GltfPlugin::default().build(app);
    }

    fn finish(&self, app: &mut App) {
        let GltfPlugin {
            default_sampler,
            mut custom_vertex_attributes,
            convert_coordinates,
            skinned_mesh_bounds_policy,
            mesh_compression,
        } = GltfPlugin::default();
        custom_vertex_attributes.insert("PIN".into(), MASK);
        let world = app.world();
        let support = world.get_resource::<CompressedImageFormatSupport>();
        // Without a GPU, nothing.
        let support = support.map_or(CompressedImageFormats::NONE, |support| support.0);
        let sampler = DefaultGltfImageSampler::new(&default_sampler);
        let own = GltfLoader {
            supported_compressed_formats: support,
            custom_vertex_attributes,
            default_sampler: sampler.get_internal(),
            default_convert_coordinates: convert_coordinates,
            extensions: world.resource::<GltfExtensionHandlers>().0.clone(),
            default_skinned_mesh_bounds_policy: skinned_mesh_bounds_policy,
            default_mesh_compression: mesh_compression,
        };
        let project = world.resource::<Project>().0.clone();
        let draws = world.contains_resource::<Drawing>();
        let kitchen = format(support).map(|format| {
            let (orders, asked) = channel();
            let (tell, done) = channel();
            let cooking = Arc::new(AtomicUsize::new(0));
            let kitchen = Kitchen {
                project: project.clone(),
                format,
                orders,
                cooking: cooking.clone(),
            };
            // One that is there for a single picture would end before a model is cooked.
            if !draws {
                thread::spawn(move || work(project, format, asked, tell));
                app.insert_resource(Done {
                    reports: Mutex::new(done),
                    ready: Vec::new(),
                    cooking,
                    waited: None,
                });
            }
            kitchen
        });
        app.insert_resource(sampler)
            .register_asset_loader(Loader { own, kitchen });
    }
}

struct Kitchen {
    project: PathBuf,
    format: Format,
    /// Files to be cooked, by their paths in the project.
    orders: Sender<String>,
    /// How many of them are not shown yet as they are cooked.
    cooking: Arc<AtomicUsize>,
}

struct Loader {
    own: GltfLoader,
    kitchen: Option<Kitchen>,
}

/// That of Bevy's own loader, whose place this one takes.
impl TypePath for Loader {
    fn type_path() -> &'static str {
        GltfLoader::type_path()
    }

    fn short_type_path() -> &'static str {
        GltfLoader::short_type_path()
    }
}

impl AssetLoader for Loader {
    type Asset = Gltf;
    type Settings = GltfLoaderSettings;
    type Error = GltfError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        settings: &GltfLoaderSettings,
        context: &mut LoadContext<'_>,
    ) -> Result<Gltf, GltfError> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        if let Some(Kitchen {
            project,
            format,
            orders,
            cooking,
        }) = &self.kitchen
            && let Ok(file) = context.path().path().strip_prefix(project)
            && let Some(file) = file.to_str().map(str::to_owned)
            // One that is broken is better explained below.
            && let Ok(source) = Source::open(project, &file, &bytes)
        {
            let cooked = source.cooked(project, *format);
            match fs::read(&cooked) {
                Ok(bytes) => {
                    match GltfLoader::load_gltf(&self.own, &bytes, context, settings).await {
                        Ok(gltf) => return Ok(gltf),
                        Err(error) => {
                            warn!("{} is thrown away: {error}", cooked.display());
                            // The next engine has it cooked again. This one might do so forever.
                            let _ = fs::remove_file(cooked);
                        }
                    }
                }
                Err(_) => {
                    // Fails only when the engine is about to end, or draws a single picture.
                    cooking.fetch_add(1, Ordering::Relaxed);
                    if orders.send(file).is_err() {
                        cooking.fetch_sub(1, Ordering::Relaxed);
                    }
                }
            }
        }
        GltfLoader::load_gltf(&self.own, &bytes, context, settings).await
    }

    fn extensions(&self) -> &[&str] {
        self.own.extensions()
    }
}

/// Cooks what is asked for, one after the other, with a part of the machine that a game can spare.
fn work(project: PathBuf, format: Format, asked: Receiver<String>, tell: Sender<Report>) {
    let threads = thread::available_parallelism().map_or(1, |all| all.get().div_ceil(4));
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build();
    let pool = match pool {
        Ok(pool) => pool,
        Err(error) => return warn!("models are not cooked: {error}"),
    };
    for file in asked {
        let report = pool.install(|| locus_cook::cook(&project, &file, format));
        if tell.send(report).is_err() {
            return;
        }
    }
}

#[derive(Resource)]
pub struct Done {
    reports: Mutex<Receiver<Report>>,
    /// Those to be shown, once what they take the place of is there.
    ready: Vec<String>,
    cooking: Arc<AtomicUsize>,
    /// Since when a picture waits for them.
    waited: Option<Instant>,
}

/// Whether a picture can be taken. Until a file is cooked its textures have no mips, and flicker from some metres on.
pub fn settle(world: &mut World) -> bool {
    /// Clients wait for an answer for two minutes, and a project may have hundreds of files.
    const LONGEST: Duration = Duration::from_secs(60);
    let is_swapping = model::is_swapping(world);
    let Some(mut done) = world.get_resource_mut::<Done>() else {
        return true;
    };
    let left = done.cooking.load(Ordering::Relaxed);
    if left == 0 {
        done.waited = None;
        return !is_swapping;
    }
    let since = *done.waited.get_or_insert_with(Instant::now);
    if since.elapsed() < LONGEST {
        return false;
    }
    warn!(
        "{left} models are still being cooked, and are drawn from their sources; `locus cook` does it ahead"
    );
    true
}

pub fn serve(world: &mut World) {
    let mut done_with = 0;
    let mut done = world.resource_mut::<Done>();
    let Done { reports, ready, .. } = &mut *done;
    for Report { file, did } in reports.get_mut().expect("nobody panics with it").try_iter() {
        match did {
            Did::Fresh { .. } | Did::Cooked { .. } => {
                info!("{file} is cooked");
                ready.push(file);
            }
            Did::Failed { error } => {
                done_with += 1;
                warn!("{file} can't be cooked: {error}");
            }
        }
    }
    let ready = std::mem::take(ready);
    let count = ready.len();
    let waiting: Vec<String> = ready
        .into_iter()
        .filter(|file| !model::swap(world, file))
        .collect();
    done_with += count - waiting.len();
    let mut done = world.resource_mut::<Done>();
    done.ready = waiting;
    done.cooking.fetch_sub(done_with, Ordering::Relaxed);
}
