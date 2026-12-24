//! What DLSS needs beside the light that rays brought, to take the place of our own evening out (`guides.wesl`).

use bevy::anti_alias::dlss::ViewDlssRayReconstructionTextures as Guides;
use bevy::asset::{embedded_asset, load_embedded_asset};
use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::prelude::*;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::render_resource::binding_types::{
    texture_2d, texture_depth_2d, texture_storage_2d, uniform_buffer,
};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::texture::CachedTexture;
use bevy::render::view::{ViewUniform, ViewUniformOffset, ViewUniforms};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

use super::draw::Seen;
use crate::environment::Rays;

#[derive(Resource)]
struct Pass {
    layout: BindGroupLayoutDescriptor,
    pipeline: CachedComputePipelineId,
}

pub fn build(app: &mut App) {
    embedded_asset!(app, "guides.wesl");
}

pub fn finish(app: &mut App) {
    app.sub_app_mut(RenderApp)
        .add_systems(RenderStartup, begin)
        .add_systems(Render, make.in_set(RenderSystems::PrepareResources))
        .add_systems(Core3d, tell.in_set(Core3dSystems::MainPass));
}

fn begin(mut commands: Commands, cache: Res<PipelineCache>, assets: Res<AssetServer>) {
    let store = |form| texture_storage_2d(form, StorageTextureAccess::WriteOnly);
    let layout = BindGroupLayoutDescriptor::new(
        "rays_guides",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<ViewUniform>(true),
                texture_depth_2d(),
                texture_2d(TextureSampleType::Uint),
                texture_2d(TextureSampleType::Float { filterable: false }),
                store(TextureFormat::Rgba8Unorm),
                store(TextureFormat::Rgba8Unorm),
                store(TextureFormat::Rgba16Float),
                store(TextureFormat::R32Float),
                store(TextureFormat::Rg16Float),
            ),
        ),
    );
    let pipeline = cache.queue_compute_pipeline(ComputePipelineDescriptor {
        label: Some("rays_guides".into()),
        layout: vec![layout.clone()],
        shader: load_embedded_asset!(assets.as_ref(), "guides.wesl"),
        ..default()
    });
    commands.insert_resource(Pass { layout, pipeline });
}

fn make(
    views: Query<(Entity, &Rays, Seen, Option<&Guides>)>,
    device: Res<RenderDevice>,
    mut commands: Commands,
) {
    for (entity, rays, seen, guides) in &views {
        if *rays != Rays::Raw {
            if guides.is_some() {
                commands.entity(entity).remove::<Guides>();
            }
            continue;
        }
        let size = seen.drawn();
        let size = Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        };
        if guides.is_some_and(|guides| guides.depth.texture.size() == size) {
            continue;
        }
        let picture = |format| {
            let texture = device.create_texture(&TextureDescriptor {
                label: Some("rays_guides"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING,
                view_formats: &[],
            });
            CachedTexture {
                default_view: texture.create_view(&default()),
                texture,
            }
        };
        commands.entity(entity).insert(Guides {
            diffuse_albedo: picture(TextureFormat::Rgba8Unorm),
            specular_albedo: picture(TextureFormat::Rgba8Unorm),
            normal_roughness: picture(TextureFormat::Rgba16Float),
            depth: picture(TextureFormat::R32Float),
            specular_motion_vectors: picture(TextureFormat::Rg16Float),
        });
    }
}

fn tell(
    view: ViewQuery<(&Guides, &ViewPrepassTextures, &ViewUniformOffset)>,
    pass: Res<Pass>,
    cache: Res<PipelineCache>,
    uniforms: Res<ViewUniforms>,
    mut ctx: RenderContext,
) {
    let (guides, seen, offset) = view.into_inner();
    let (Some(pipeline), Some(view), Some(depth), Some(looks), Some(motions)) = (
        cache.get_compute_pipeline(pass.pipeline),
        uniforms.uniforms.binding(),
        seen.depth_only_view(),
        seen.deferred_view(),
        seen.motion_vectors_view(),
    ) else {
        return;
    };
    let group = ctx.render_device().create_bind_group(
        "rays_guides",
        &cache.get_bind_group_layout(&pass.layout),
        &BindGroupEntries::sequential((
            view,
            depth,
            looks,
            motions,
            &guides.diffuse_albedo.default_view,
            &guides.specular_albedo.default_view,
            &guides.normal_roughness.default_view,
            &guides.depth.default_view,
            &guides.specular_motion_vectors.default_view,
        )),
    );
    let size = guides.depth.texture.size();
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx
        .command_encoder()
        .begin_compute_pass(&ComputePassDescriptor {
            label: Some("rays_guides"),
            timestamp_writes: None,
        });
    let span = diagnostics.pass_span(&mut pass, "rays_guides");
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &group, &[offset.offset]);
    pass.dispatch_workgroups(size.width.div_ceil(8), size.height.div_ceil(8), 1);
    span.end(&mut pass);
}
