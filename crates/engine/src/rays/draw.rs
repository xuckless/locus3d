//! What the renderer does for `rays`: from every second pixel both ways it follows a ray or two, evens out what they bring,
//! over time and with what lies beside, and then lights the picture with it. The evening out is our own, after the
//! spatiotemporal variance-guided filtering of Schied and others (2017).

use bevy::asset::{embedded_asset, load_embedded_asset};
use bevy::camera::MainPassResolutionOverride;
use bevy::core_pipeline::core_3d::main_opaque_pass_3d;
use bevy::core_pipeline::deferred::copy_lighting_id::DeferredLightingIdDepthTexture;
use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::diagnostic::FrameCount;
use bevy::ecs::query::QueryData;
use bevy::pbr::deferred::{
    DeferredLightingLayout, PbrDeferredLightingDepthId, SkipDeferredLighting,
};
use bevy::pbr::{ExtractedPointLight, MeshPipelineKey, MeshViewBindGroup, ViewKeyCache};
use bevy::prelude::*;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::extract_component::ComponentUniforms;
use bevy::render::render_resource::binding_types::{
    texture_2d, texture_depth_2d, texture_storage_2d, uniform_buffer, uniform_buffer_sized,
};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::sync_world::RenderEntity;
use bevy::render::view::{ExtractedView, ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms};
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use bevy::solari::scene::RaytracingSceneBindings;

use crate::environment::Rays;

/// So many lamps are looked at where light bounces, the strongest there first.
const LAMPS: usize = 64;
/// Each time with what lies twice as far beside.
const SMOOTHED: usize = 4;
/// From every so manieth pixel both ways rays go out, by what `Rays` says.
const EVERY: [u32; 2] = [2, 1];
const FORM: TextureFormat = TextureFormat::Rgba16Float;

#[derive(ShaderType, Clone, Copy, Default)]
struct Lamp {
    place: Vec3,
    range: f32,
    /// In lumens for each steradian.
    color: Vec3,
    /// Of the angle of a spot light, where its light begins to fade and where it ends.
    inner: f32,
    towards: Vec3,
    outer: f32,
}

#[derive(ShaderType, Clone, Copy)]
struct Numbers {
    frame: u32,
    lamps: u32,
    all: [Lamp; LAMPS],
}

#[derive(Resource, Default)]
struct Told(Option<UniformBuffer<Numbers>>);

/// A step that works on the whole picture.
struct Pass {
    layout: BindGroupLayoutDescriptor,
    pipeline: CachedComputePipelineId,
}

#[derive(Resource)]
struct Passes {
    trace: Pass,
    settle: Pass,
    smooth: Vec<Pass>,
    /// The pictures with which the light is put on.
    light: BindGroupLayoutDescriptor,
    shader: Handle<Shader>,
}

/// The pictures of a view, as wide and high as `EVERY` says. Those in twos are of this frame and of the last, in turns.
#[derive(Component)]
struct Pictures {
    size: UVec2,
    frame: usize,
    /// What the rays brought: from all sides, and as a reflection.
    raw: [TextureView; 2],
    /// Where the pixels are: the normal, and how far away.
    ground: [TextureView; 2],
    /// Evened out over time, and over how many frames.
    past: [[TextureView; 2]; 2],
    /// The means of how bright they were, and of its square.
    moments: [TextureView; 2],
    work: [[TextureView; 2]; 2],
}

/// The pipeline with which a view is lit.
#[derive(Component)]
struct Lit(CachedRenderPipelineId);

pub fn build(app: &mut App) {
    embedded_asset!(app, "trace.wesl");
    embedded_asset!(app, "settle.wesl");
    embedded_asset!(app, "smooth.wesl");
    embedded_asset!(app, "light.wesl");
}

pub fn finish(app: &mut App) {
    let render = app.sub_app_mut(RenderApp);
    render
        .init_resource::<Told>()
        .add_systems(
            RenderStartup,
            begin.after(bevy::render::init_gpu_resource::<RaytracingSceneBindings>),
        )
        .add_systems(ExtractSchedule, extract)
        .add_systems(
            Render,
            (
                (tell, make).in_set(RenderSystems::PrepareResources),
                choose.in_set(RenderSystems::Prepare),
            ),
        )
        .add_systems(
            Core3d,
            (follow, light)
                .chain()
                .before(main_opaque_pass_3d)
                .in_set(Core3dSystems::MainPass),
        );
}

fn extract(
    cameras: Extract<Query<(RenderEntity, &Camera, Option<&Rays>)>>,
    mut commands: Commands,
) {
    for (entity, camera, rays) in &cameras {
        let Ok(mut entity) = commands.get_entity(entity) else {
            continue;
        };
        match rays.filter(|_| camera.is_active) {
            // Bevy's own light would be put on as well.
            Some(rays) => entity.insert((*rays, SkipDeferredLighting)),
            None => entity.remove::<(Rays, SkipDeferredLighting, Pictures, Lit)>(),
        };
    }
}

fn begin(
    mut commands: Commands,
    cache: Res<PipelineCache>,
    scene: Res<RaytracingSceneBindings>,
    assets: Res<AssetServer>,
) {
    let read = || texture_2d(TextureSampleType::Float { filterable: false });
    let store = || texture_storage_2d(FORM, StorageTextureAccess::WriteOnly);
    let pass = |label: &'static str, scene, entries: &[BindGroupLayoutEntry], shader, defs| {
        let layout = BindGroupLayoutDescriptor::new(label, entries);
        let layouts: Vec<_> = Option::into_iter(scene).chain([layout.clone()]).collect();
        let pipeline = cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some(label.into()),
            layout: layouts,
            shader,
            shader_defs: defs,
            ..default()
        });
        Pass { layout, pipeline }
    };
    let trace = BindGroupLayoutEntries::sequential(
        ShaderStages::COMPUTE,
        (
            uniform_buffer::<ViewUniform>(true),
            uniform_buffer_sized(false, Some(Numbers::min_size())),
            texture_depth_2d(),
            texture_2d(TextureSampleType::Uint),
            store(),
            store(),
            store(),
        ),
    );
    let settle = BindGroupLayoutEntries::sequential(
        ShaderStages::COMPUTE,
        (
            read(),
            read(),
            read(),
            read(),
            read(),
            read(),
            read(),
            read(),
            store(),
            store(),
            store(),
            store(),
            store(),
        ),
    );
    let smooth = BindGroupLayoutEntries::sequential(
        ShaderStages::COMPUTE,
        (read(), read(), read(), store(), store()),
    );
    let light = BindGroupLayoutDescriptor::new(
        "rays_light",
        &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (read(), read(), read())),
    );
    let smoothed = load_embedded_asset!(assets.as_ref(), "smooth.wesl");
    commands.insert_resource(Passes {
        trace: pass(
            "rays_trace",
            Some(scene.bind_group_layout.clone()),
            &trace,
            load_embedded_asset!(assets.as_ref(), "trace.wesl"),
            Vec::new(),
        ),
        settle: pass(
            "rays_settle",
            None,
            &settle,
            load_embedded_asset!(assets.as_ref(), "settle.wesl"),
            Vec::new(),
        ),
        smooth: (0..SMOOTHED)
            .map(|round| {
                let step = ("STEP".into(), 1 << round);
                let step = bevy::shader::ShaderDefVal::Int(step.0, step.1);
                pass("rays_smooth", None, &smooth, smoothed.clone(), vec![step])
            })
            .collect(),
        light,
        shader: load_embedded_asset!(assets.as_ref(), "light.wesl"),
    });
}

/// Tells the shaders the time and the lamps.
fn tell(
    views: Query<&ExtractedView, With<Rays>>,
    lamps: Query<&ExtractedPointLight>,
    time: Res<FrameCount>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut told: ResMut<Told>,
) {
    let Some(view) = views.iter().next() else {
        return;
    };
    let eye = view.world_from_view.translation();
    let mut all: Vec<(f32, Lamp)> = (lamps.iter())
        .map(|lamp| {
            let place = lamp.transform.translation();
            // As Bevy has it for a lamp that shines to all sides, and for a spot.
            let (inner, outer) = lamp
                .spot_light_angles
                .map_or((-1.0, -2.0), |(inner, outer)| (inner.cos(), outer.cos()));
            let here = lamp.intensity / place.distance_squared(eye).max(1.0);
            let lamp = Lamp {
                place,
                range: lamp.range,
                color: lamp.color.to_vec3() * lamp.intensity,
                inner,
                towards: lamp.transform.forward().into(),
                outer,
            };
            (here, lamp)
        })
        .collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut numbers = Numbers {
        frame: time.0,
        lamps: all.len().min(LAMPS) as u32,
        all: [Lamp::default(); LAMPS],
    };
    for (into, (_, lamp)) in numbers.all.iter_mut().zip(all) {
        *into = lamp;
    }
    let mut buffer = told
        .0
        .take()
        .unwrap_or_else(|| UniformBuffer::from(numbers));
    buffer.set(numbers);
    buffer.write_buffer(&device, &queue);
    told.0 = Some(buffer);
}

/// What was drawn of a view, and in how large a corner of the pictures if not in all of them.
#[derive(QueryData)]
pub struct Seen {
    pictures: &'static ViewPrepassTextures,
    corner: Option<&'static MainPassResolutionOverride>,
}

impl SeenItem<'_, '_> {
    pub fn drawn(&self) -> UVec2 {
        let whole = self.pictures.size;
        (self.corner).map_or(uvec2(whole.width, whole.height), |corner| corner.0)
    }
}

/// Makes the pictures of a new view, or of one that has another size.
fn make(
    mut views: Query<(Entity, &Rays, Seen, Option<&mut Pictures>)>,
    device: Res<RenderDevice>,
    mut commands: Commands,
) {
    for (entity, rays, seen, pictures) in &mut views {
        let every = EVERY[*rays as usize];
        let size = (seen.drawn() + every - 1) / every;
        if let Some(mut pictures) = pictures
            && pictures.size == size
        {
            pictures.frame += 1;
            continue;
        }
        // What evens out is not used on raw ones.
        let rest = match rays {
            Rays::Smoothed => size,
            Rays::Raw => UVec2::ONE,
        };
        let picture = |size: UVec2| {
            let picture = device.create_texture(&TextureDescriptor {
                label: Some("rays"),
                size: Extent3d {
                    width: size.x,
                    height: size.y,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: FORM,
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING,
                view_formats: &[],
            });
            picture.create_view(&default())
        };
        let two = |size| [picture(size), picture(size)];
        commands.entity(entity).insert(Pictures {
            size,
            frame: 0,
            raw: two(size),
            ground: two(size),
            past: [two(rest), two(rest)],
            moments: two(rest),
            work: [two(rest), two(rest)],
        });
    }
}

/// Bevy's way to put on the light, with the light from all sides left out and ours in its place.
fn choose(
    views: Query<(Entity, &ExtractedView), With<Rays>>,
    keys: Res<ViewKeyCache>,
    layout: Res<DeferredLightingLayout>,
    passes: Res<Passes>,
    cache: Res<PipelineCache>,
    mut known: Local<Vec<(MeshPipelineKey, CachedRenderPipelineId)>>,
    mut commands: Commands,
) {
    for (entity, view) in &views {
        let Some(key) = keys.get(&view.retained_view_entity) else {
            continue;
        };
        let pipeline = match known.iter().find(|(known, _)| known == key) {
            Some((_, pipeline)) => *pipeline,
            None => {
                let mut pipeline = layout.specialize(*key - MeshPipelineKey::ENVIRONMENT_MAP);
                pipeline.label = Some("rays_light".into());
                pipeline.layout.push(passes.light.clone());
                let fragment = pipeline.fragment.as_mut().expect("it draws");
                fragment.shader = passes.shader.clone();
                let pipeline = cache.queue_render_pipeline(pipeline);
                known.push((*key, pipeline));
                pipeline
            }
        };
        commands.entity(entity).insert(Lit(pipeline));
    }
}

fn follow(
    view: ViewQuery<(&Rays, &Pictures, &ViewPrepassTextures, &ViewUniformOffset)>,
    passes: Res<Passes>,
    cache: Res<PipelineCache>,
    scene: Res<RaytracingSceneBindings>,
    uniforms: Res<ViewUniforms>,
    told: Res<Told>,
    mut ctx: RenderContext,
) {
    let (rays, pictures, seen, offset) = view.into_inner();
    let (Some(scene), Some(view), Some(told), Some(depth), Some(looks), Some(motion)) = (
        &scene.bind_group,
        uniforms.uniforms.binding(),
        told.0.as_ref().and_then(|told| told.binding()),
        seen.depth_only_view(),
        seen.deferred_view(),
        seen.motion_vectors_view(),
    ) else {
        return;
    };
    let ready = |pass: &Pass| cache.get_compute_pipeline(pass.pipeline).is_some();
    let all = [&passes.trace, &passes.settle].into_iter();
    if !all.chain(&passes.smooth).all(ready) {
        return;
    }
    let (now, last) = (pictures.frame % 2, (pictures.frame + 1) % 2);
    let device = ctx.render_device().clone();
    let group = |pass: &Pass, entries: &[BindGroupEntry]| {
        device.create_bind_group("rays", &cache.get_bind_group_layout(&pass.layout), entries)
    };
    let trace = group(
        &passes.trace,
        &BindGroupEntries::sequential((
            view,
            told,
            depth,
            looks,
            &pictures.raw[0],
            &pictures.raw[1],
            &pictures.ground[now],
        )),
    );
    let settle = group(
        &passes.settle,
        &BindGroupEntries::sequential((
            &pictures.raw[0],
            &pictures.raw[1],
            &pictures.ground[now],
            &pictures.ground[last],
            &pictures.past[last][0],
            &pictures.past[last][1],
            &pictures.moments[last],
            motion,
            &pictures.past[now][0],
            &pictures.past[now][1],
            &pictures.moments[now],
            &pictures.work[0][0],
            &pictures.work[0][1],
        )),
    );
    let smooth: Vec<BindGroup> = (passes.smooth.iter().enumerate())
        .map(|(round, pass)| {
            let (from, into) = (&pictures.work[round % 2], &pictures.work[(round + 1) % 2]);
            let entries = BindGroupEntries::sequential((
                &from[0],
                &from[1],
                &pictures.ground[now],
                &into[0],
                &into[1],
            ));
            group(pass, &entries)
        })
        .collect();
    let groups = (pictures.size + 7) / 8;
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx
        .command_encoder()
        .begin_compute_pass(&ComputePassDescriptor {
            label: Some("rays"),
            timestamp_writes: None,
        });
    let span = diagnostics.pass_span(&mut pass, "rays");
    pass.set_pipeline(
        cache
            .get_compute_pipeline(passes.trace.pipeline)
            .expect("asked above"),
    );
    pass.set_bind_group(0, scene, &[]);
    pass.set_bind_group(1, &trace, &[offset.offset]);
    pass.dispatch_workgroups(groups.x, groups.y, 1);
    let rest = [(&passes.settle, &settle)].into_iter();
    let rest = rest.chain(passes.smooth.iter().zip(&smooth));
    for (of, group) in rest.filter(|_| *rays == Rays::Smoothed) {
        pass.set_pipeline(
            cache
                .get_compute_pipeline(of.pipeline)
                .expect("asked above"),
        );
        pass.set_bind_group(0, group, &[]);
        pass.dispatch_workgroups(groups.x, groups.y, 1);
    }
    span.end(&mut pass);
}

fn light(
    view: ViewQuery<(
        &Rays,
        &Pictures,
        &Lit,
        &MeshViewBindGroup,
        &ViewTarget,
        &DeferredLightingIdDepthTexture,
    )>,
    passes: Res<Passes>,
    cache: Res<PipelineCache>,
    ids: Res<ComponentUniforms<PbrDeferredLightingDepthId>>,
    mut ctx: RenderContext,
) {
    let (rays, pictures, lit, mesh_view, target, depth) = view.into_inner();
    let (Some(pipeline), Some(id)) = (cache.get_render_pipeline(lit.0), ids.uniforms().binding())
    else {
        return;
    };
    let device = ctx.render_device().clone();
    let id_layout = BindGroupLayoutDescriptor::new(
        "deferred_lighting_layout",
        &BindGroupLayoutEntries::single(
            ShaderStages::VERTEX_FRAGMENT,
            uniform_buffer::<PbrDeferredLightingDepthId>(false),
        ),
    );
    let id = device.create_bind_group(
        "rays_id",
        &cache.get_bind_group_layout(&id_layout),
        &BindGroupEntries::single(id),
    );
    let done = match rays {
        Rays::Smoothed => &pictures.work[SMOOTHED % 2],
        Rays::Raw => &pictures.raw,
    };
    let bounced = device.create_bind_group(
        "rays_light",
        &cache.get_bind_group_layout(&passes.light),
        &BindGroupEntries::sequential((&done[0], &done[1], &pictures.ground[pictures.frame % 2])),
    );
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("rays_light"),
        color_attachments: &[Some(target.get_color_attachment())],
        depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
            view: &depth.texture.default_view,
            depth_ops: Some(Operations {
                load: LoadOp::Load,
                store: StoreOp::Discard,
            }),
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    let span = diagnostics.pass_span(&mut pass, "rays_light");
    pass.set_render_pipeline(pipeline);
    pass.set_bind_group(0, &mesh_view.main, &mesh_view.main_offsets);
    pass.set_bind_group(1, &mesh_view.binding_array, &[]);
    pass.set_bind_group(2, &id, &[]);
    pass.set_bind_group(3, &bounced, &[]);
    pass.draw(0..3, 0..1);
    span.end(&mut pass);
}
