//! Models as the cooker leaves them (`locus_cook`): the loader takes the cooked version of a file where there is one, and the
//! file itself where there is none. That is then cooked in the background and takes its place between two frames. Only
//! pictures wait for it, and nothing but how fast and how smoothly a model is shown depends on it.
//!
//! In a finished game the files are the cooked ones, under the names of their sources.

#[cfg(feature = "tools")]
mod kitchen;

use bevy::asset::io::Reader;
use bevy::asset::{AssetLoader, LoadContext};
use bevy::gltf::extensions::GltfExtensionHandlers;
use bevy::gltf::{
    DefaultGltfImageSampler, Gltf, GltfError, GltfLoader, GltfLoaderSettings, GltfPlugin,
};
use bevy::image::{CompressedImageFormatSupport, CompressedImageFormats};
use bevy::mesh::{MeshVertexAttribute, VertexFormat};
use bevy::prelude::*;
use locus_cook::Format;

#[cfg(feature = "tools")]
use kitchen::Kitchen;
#[cfg(feature = "tools")]
pub use kitchen::settle;

/// In a finished game nothing is cooked.
#[cfg(not(feature = "tools"))]
pub fn settle(_: &mut World) -> bool {
    true
}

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
        #[cfg(feature = "tools")]
        let kitchen = format(support).and_then(|format| Kitchen::open(app, format));
        app.insert_resource(sampler).register_asset_loader(Loader {
            own,
            #[cfg(feature = "tools")]
            kitchen,
        });
    }
}

struct Loader {
    own: GltfLoader,
    #[cfg(feature = "tools")]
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
        #[cfg(feature = "tools")]
        if let Some(kitchen) = &self.kitchen
            && let Some((cooked, bytes)) = kitchen.find(context.path().path(), &bytes)
        {
            match GltfLoader::load_gltf(&self.own, &bytes, context, settings).await {
                Ok(gltf) => return Ok(gltf),
                Err(error) => {
                    warn!("{} is thrown away: {error}", cooked.display());
                    // The next engine has it cooked again. This one might do so forever.
                    let _ = std::fs::remove_file(cooked);
                }
            }
        }
        GltfLoader::load_gltf(&self.own, &bytes, context, settings).await
    }

    fn extensions(&self) -> &[&str] {
        self.own.extensions()
    }
}
