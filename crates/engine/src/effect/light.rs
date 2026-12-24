//! The light and the haze around each effect, for its particles: a box of cells that is filled anew for each view with
//! Bevy's own lights, shadow maps and fog. Hanabi's shaders can't reach those, but they can read a picture.

use bevy::asset::{RenderAssetUsages, embedded_asset, load_embedded_asset};
use bevy::core_pipeline::core_3d::main_opaque_pass_3d;
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::pbr::deferred::DeferredLightingLayout;
use bevy::pbr::{MeshPipelineKey, MeshViewBindGroup, ViewKeyCache};
use bevy::prelude::*;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::uniform_buffer_sized;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::ExtractedView;
use bevy::render::{ExtractSchedule, MainWorld, Render, RenderApp, RenderStartup, RenderSystems};
use half::f16;

use super::ground::SQUARES;

/// Cells to each side of a box.
pub const CELLS: u32 = 12;
/// The layers of a box lie so many beside each other in the picture.
pub const ACROSS: u32 = 4;
const TILE: UVec2 = uvec2(CELLS * ACROSS, CELLS * CELLS.div_ceil(ACROSS));
const MOST: usize = (SQUARES * SQUARES) as usize;
const FORM: TextureFormat = TextureFormat::Rgba16Float;

/// The box around an effect.
#[derive(ShaderType, Clone, Copy, Default)]
struct Room {
    from: Vec3,
    /// How wide a cell is.
    cell: f32,
    /// Where it lies in the pictures.
    tile: UVec2,
}

/// Those of this frame, with what there is of them for the shaders.
#[derive(Resource, Clone)]
pub struct Rooms {
    all: Vec<Room>,
    /// The light, with how much is seen through the haze; where it comes from; and the haze.
    pub pictures: [Handle<Image>; 3],
}

impl Rooms {
    pub fn new(images: &mut Assets<Image>) -> Self {
        let size = TILE * SQUARES;
        let size = Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        };
        // Dark, and without haze.
        let none = [f16::ZERO, f16::ZERO, f16::ZERO, f16::ONE].map(f16::to_le_bytes);
        let picture = || {
            let usage = RenderAssetUsages::RENDER_WORLD;
            let mut picture =
                Image::new_fill(size, TextureDimension::D2, none.as_flattened(), FORM, usage);
            picture.texture_descriptor.usage |= TextureUsages::RENDER_ATTACHMENT;
            picture
        };
        Self {
            all: Vec::new(),
            pictures: [(); 3].map(|()| images.add(picture())),
        }
    }

    pub fn clear(&mut self) {
        self.all.clear();
    }

    /// Has the cells around a place filled, `reach` metres to each side. Returns its corner and how wide a cell is.
    pub fn add(&mut self, square: u32, around: Vec3, reach: f32) -> Vec4 {
        let room = Room {
            from: around - reach,
            cell: 2.0 * reach / CELLS as f32,
            tile: uvec2(square % SQUARES, square / SQUARES) * TILE,
        };
        self.all.push(room);
        room.from.extend(room.cell)
    }
}

#[derive(Resource)]
struct Filling {
    layout: BindGroupLayoutDescriptor,
    shader: Handle<Shader>,
}

#[derive(Resource, Default)]
struct Told(Option<UniformBuffer<[Room; MOST]>>);

/// The pipeline that fills them for a view.
#[derive(Component)]
struct Fills(CachedRenderPipelineId);

pub fn plugin(app: &mut App) {
    embedded_asset!(app, "light.wesl");
    app.sub_app_mut(RenderApp)
        .init_resource::<Told>()
        .add_systems(RenderStartup, begin)
        .add_systems(
            ExtractSchedule,
            |main: Res<MainWorld>, mut commands: Commands| {
                commands.insert_resource(main.resource::<Rooms>().clone());
            },
        )
        .add_systems(
            Render,
            (
                tell.in_set(RenderSystems::PrepareResources),
                choose.in_set(RenderSystems::Prepare),
            ),
        )
        .add_systems(
            Core3d,
            fill.before(main_opaque_pass_3d)
                .in_set(Core3dSystems::MainPass),
        );
}

fn begin(mut commands: Commands, assets: Res<AssetServer>) {
    let rooms = uniform_buffer_sized(false, Some(<[Room; MOST]>::min_size()));
    commands.insert_resource(Filling {
        layout: BindGroupLayoutDescriptor::new(
            "effect_light",
            &BindGroupLayoutEntries::single(ShaderStages::VERTEX_FRAGMENT, rooms),
        ),
        shader: load_embedded_asset!(assets.as_ref(), "light.wesl"),
    });
}

fn tell(
    rooms: Res<Rooms>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut told: ResMut<Told>,
) {
    if rooms.all.is_empty() {
        return;
    }
    let mut all = [Room::default(); MOST];
    all[..rooms.all.len()].copy_from_slice(&rooms.all);
    let buffer = told.0.get_or_insert_with(|| UniformBuffer::from(all));
    buffer.set(all);
    buffer.write_buffer(&device, &queue);
}

/// Bevy's pipeline for lighting a view, with other work to do.
fn choose(
    views: Query<(Entity, &ExtractedView), With<MeshViewBindGroup>>,
    keys: Res<ViewKeyCache>,
    layout: Res<DeferredLightingLayout>,
    filling: Res<Filling>,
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
                let mut pipeline = layout.specialize(*key);
                pipeline.label = Some("effect_light".into());
                pipeline.layout[2] = filling.layout.clone();
                pipeline.depth_stencil = None;
                pipeline.vertex.shader = filling.shader.clone();
                let fragment = pipeline.fragment.as_mut().expect("it draws");
                fragment.shader = filling.shader.clone();
                fragment.targets = vec![Some(FORM.into()); 3];
                let pipeline = cache.queue_render_pipeline(pipeline);
                known.push((*key, pipeline));
                pipeline
            }
        };
        commands.entity(entity).insert(Fills(pipeline));
    }
}

fn fill(
    view: ViewQuery<(&Fills, &MeshViewBindGroup)>,
    rooms: Res<Rooms>,
    told: Res<Told>,
    filling: Res<Filling>,
    pictures: Res<RenderAssets<GpuImage>>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (fills, mesh_view) = view.into_inner();
    let [Some(light), Some(lean), Some(haze)] = rooms
        .pictures
        .each_ref()
        .map(|picture| pictures.get(picture))
    else {
        return;
    };
    let (Some(pipeline), Some(told)) = (
        cache.get_render_pipeline(fills.0),
        told.0.as_ref().and_then(|told| told.binding()),
    ) else {
        return;
    };
    if rooms.all.is_empty() {
        return;
    }
    let told = ctx.render_device().create_bind_group(
        "effect_light",
        &cache.get_bind_group_layout(&filling.layout),
        &BindGroupEntries::single(told),
    );
    // What is not of this frame's boxes nobody reads.
    let into = [light, lean, haze].map(|picture| {
        Some(RenderPassColorAttachment {
            view: &picture.texture_view,
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load: LoadOp::Clear(default()),
                store: StoreOp::Store,
            },
        })
    });
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("effect_light"),
        color_attachments: &into,
        ..default()
    });
    let span = diagnostics.pass_span(&mut pass, "effect_light");
    pass.set_render_pipeline(pipeline);
    pass.set_bind_group(0, &mesh_view.main, &mesh_view.main_offsets);
    pass.set_bind_group(1, &mesh_view.binding_array, &[]);
    pass.set_bind_group(2, &told, &[]);
    pass.draw(0..6, 0..rooms.all.len() as u32);
    span.end(&mut pass);
}
