//! Puts new texels over a square of a picture that the GPU has. Bevy sends a changed picture whole, which is too much for
//! each move of a brush.

use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    Extent3d, Origin3d, TexelCopyBufferLayout, TexelCopyTextureInfo, TextureAspect,
};
use bevy::render::renderer::RenderQueue;
use bevy::render::texture::GpuImage;
use bevy::render::{ExtractSchedule, MainWorld, Render, RenderApp, RenderSystems};

pub struct Upload {
    pub picture: Handle<Image>,
    /// Where the square begins, a multiple of its side.
    pub from: UVec2,
    /// A power of two. What reaches beyond the picture is left out.
    pub side: u32,
    /// Those of the square, then of its smaller versions. Versions of the picture that have less than a texel for the
    /// square stay as they are; so far away nobody sees that.
    pub texels: Vec<u8>,
}

/// Those that wait for the renderer. Only an engine with one has it.
#[derive(Resource, Default)]
pub struct Uploads(pub Vec<Upload>);

pub fn plugin(app: &mut App) {
    let Some(render) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render
        .init_resource::<Uploads>()
        .add_systems(
            ExtractSchedule,
            |mut main: ResMut<MainWorld>, mut uploads: ResMut<Uploads>| {
                uploads.0.append(&mut main.resource_mut::<Uploads>().0);
            },
        )
        .add_systems(Render, upload.in_set(RenderSystems::PrepareResources));
    app.init_resource::<Uploads>();
}

fn upload(
    mut uploads: ResMut<Uploads>,
    pictures: Res<RenderAssets<GpuImage>>,
    queue: Res<RenderQueue>,
) {
    uploads.0.retain(|upload| {
        let Some(picture) = pictures.get(&upload.picture) else {
            // It is on its way, as it was before this change.
            return true;
        };
        let about = &picture.texture_descriptor;
        let texel = about.format.block_copy_size(None).expect("a plain format");
        let mut begin = 0;
        for version in 0..=upload.side.ilog2().min(about.mip_level_count - 1) {
            let side = upload.side >> version;
            let from = upload.from / (1 << version);
            let whole = uvec2(about.size.width, about.size.height) / (1 << version);
            let size = whole.saturating_sub(from).min(UVec2::splat(side));
            if size.min_element() > 0 {
                queue.write_texture(
                    TexelCopyTextureInfo {
                        texture: &picture.texture,
                        mip_level: version,
                        origin: Origin3d {
                            x: from.x,
                            y: from.y,
                            z: 0,
                        },
                        aspect: TextureAspect::All,
                    },
                    &upload.texels[begin..],
                    TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(side * texel),
                        rows_per_image: None,
                    },
                    Extent3d {
                        width: size.x,
                        height: size.y,
                        depth_or_array_layers: 1,
                    },
                );
            }
            begin += (side * side * texel) as usize;
        }
        false
    });
}
