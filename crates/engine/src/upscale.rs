//! Draws the scene smaller than it is shown, which spares the GPU, and makes the picture large again: by ourselves, or by
//! NVIDIA's DLSS where the engine was built with it (`DLSS.md`).

use bevy::anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening;
use bevy::anti_alias::taa::{TemporalAntiAliasing, temporal_anti_alias};
use bevy::asset::{embedded_asset, load_embedded_asset};
use bevy::camera::MainPassResolutionOverride;
use bevy::core_pipeline::fullscreen_material::{
    FullscreenMaterial, FullscreenMaterialBindGroup, FullscreenMaterialPlugin,
};
use bevy::core_pipeline::prepass::{MOTION_VECTOR_PREPASS_FORMAT, ViewPrepassTextures};
use bevy::core_pipeline::{Core3d, Core3dSystems, FullscreenShader};
use bevy::ecs::schedule::ScheduleConfigs;
use bevy::ecs::system::{BoxedSystem, EntityCommands};
use bevy::light::cluster::{ClusterConfig, ClusterZConfig};
use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, ViewQuery};
use bevy::render::sync_world::RenderEntity;
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use bevy::shader::ShaderRef;

#[cfg(all(feature = "dlss", not(feature = "force_disable_dlss")))]
use crate::environment::Can;

/// How the picture is made large again, if it is drawn smaller than it is shown.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Upscaling {
    /// It is drawn as large as it is shown.
    #[default]
    Off,
    /// Along the edges of the picture, and sharpened: for every GPU. Its edges are `Multisampled` for that, or `Temporal` where
    /// `rays` are followed.
    Plain(Fineness),
    /// NVIDIA's DLSS, which takes the pictures before into account and makes the edges smooth too. For an RTX GPU, and an
    /// engine that was built with it; elsewhere it is `Plain`.
    Dlss(Fineness),
}

/// How large the picture is drawn, as a part of the width and the height that it is shown with.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Fineness {
    /// All of it: `Dlss` then only makes the edges smooth.
    Whole,
    /// Two thirds.
    #[default]
    Quality,
    /// A little over a half.
    Balanced,
    /// A half: a quarter of the pixels.
    Performance,
    /// A third: a ninth of the pixels.
    UltraPerformance,
}

impl Fineness {
    pub fn share(self) -> f32 {
        match self {
            Self::Whole => 1.0,
            Self::Quality => 0.667,
            Self::Balanced => 0.58,
            Self::Performance => 0.5,
            Self::UltraPerformance => 0.333,
        }
    }
}

impl Upscaling {
    /// What is done of it, on this GPU and by this engine.
    pub fn possible(self, dlss: bool) -> Self {
        match self {
            Self::Dlss(fineness) if !dlss => Self::Plain(fineness).possible(dlss),
            Self::Plain(Fineness::Whole) => Self::Off,
            other => other,
        }
    }

    /// Whether the scene is drawn smaller. Bevy 0.20 works out the corners that are dark and the small shadows for the whole
    /// size only, so there are none then.
    pub fn is_smaller(self) -> bool {
        match self {
            Self::Off => false,
            Self::Plain(fineness) | Self::Dlss(fineness) => fineness != Fineness::Whole,
        }
    }
}

/// On a camera that draws this part of its width and height.
#[derive(Component, ExtractComponent, ShaderType, Clone, Copy, Default)]
#[extract_app(RenderApp)]
struct Enlarged {
    share: f32,
}

/// In the renderer, a view that is drawn smaller by us.
#[derive(Component)]
struct Small;

impl FullscreenMaterial for Enlarged {
    fn fragment_shader() -> ShaderRef {
        "embedded://locus_engine/enlarge.wesl".into()
    }

    // Before bloom, which reads the picture as if it were whole.
    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system
            .in_set(Core3dSystems::EarlyPostProcess)
            .after(temporal_anti_alias)
    }
}

pub struct UpscalePlugin;

impl Plugin for UpscalePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "enlarge.wesl");
        embedded_asset!(app, "nothing.wesl");
        app.add_plugins(FullscreenMaterialPlugin::<Enlarged>::default());
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render
                .add_systems(RenderStartup, begin)
                .add_systems(ExtractSchedule, shrink)
                .add_systems(Render, forget.in_set(RenderSystems::PrepareResources))
                .add_systems(
                    Core3d,
                    shorten
                        .in_set(Core3dSystems::EarlyPostProcess)
                        .before(temporal_anti_alias),
                );
        }
    }

    #[cfg(all(feature = "dlss", not(feature = "force_disable_dlss")))]
    fn finish(&self, app: &mut App) {
        let world = app.world_mut();
        let dlss = world.contains_resource::<dlss::DlssSuperResolutionSupported>();
        let rays = world.contains_resource::<dlss::DlssRayReconstructionSupported>();
        let setup = world.resource::<Setup>();
        if dlss && setup.updates {
            dlss_wgpu::check_for_updates(setup.project);
        }
        let rays_by_dlss = rays && setup.rays;
        let mut can = world.resource_mut::<Can>();
        (can.dlss, can.rays_by_dlss) = (dlss, rays_by_dlss);
    }
}

fn shrink(
    cameras: Extract<Query<(RenderEntity, &Camera, Option<&Enlarged>)>>,
    small: Query<(), With<Small>>,
    mut commands: Commands,
) {
    for (entity, camera, enlarged) in &cameras {
        let Ok(mut view) = commands.get_entity(entity) else {
            continue;
        };
        match (enlarged, camera.physical_viewport_size()) {
            (Some(enlarged), Some(size)) => {
                let size = (size.as_vec2() * enlarged.share).round().as_uvec2();
                view.insert((Small, MainPassResolutionOverride(size.max(UVec2::ONE))));
            }
            // DLSS says itself how large it wants the picture.
            _ if small.contains(entity) => {
                view.remove::<(Small, MainPassResolutionOverride)>();
            }
            _ => {}
        }
    }
}

/// Bevy 0.20 keeps what a view is bound to also when a second camera had the numbers moved to a larger buffer, and then the
/// renderer ends.
fn forget(
    views: Query<Entity, With<FullscreenMaterialBindGroup<Enlarged>>>,
    mut commands: Commands,
) {
    for view in &views {
        (commands.entity(view)).remove::<FullscreenMaterialBindGroup<Enlarged>>();
    }
}

#[derive(Resource)]
struct Shorten(CachedRenderPipelineId);

fn begin(
    mut commands: Commands,
    cache: Res<PipelineCache>,
    whole: Res<FullscreenShader>,
    assets: Res<AssetServer>,
) {
    let kept = BlendComponent {
        src_factor: BlendFactor::Zero,
        dst_factor: BlendFactor::Constant,
        operation: BlendOperation::Add,
    };
    commands.insert_resource(Shorten(cache.queue_render_pipeline(
        RenderPipelineDescriptor {
            label: Some("shorten_motion".into()),
            vertex: whole.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: load_embedded_asset!(assets.as_ref(), "nothing.wesl"),
                targets: vec![Some(ColorTargetState {
                    format: MOTION_VECTOR_PREPASS_FORMAT,
                    blend: Some(BlendState {
                        color: kept,
                        alpha: kept,
                    }),
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            ..default()
        },
    )));
}

type SmoothedSmall = (With<Small>, With<TemporalAntiAliasing>);

/// How far things moved is told as a part of the drawn picture. Bevy's smoothing over time looks that far back as a part of
/// the whole texture, of which the picture is a corner. Nothing else asks for it after that.
fn shorten(
    view: ViewQuery<
        (
            &ViewPrepassTextures,
            &ExtractedCamera,
            &MainPassResolutionOverride,
        ),
        SmoothedSmall,
    >,
    pass: Res<Shorten>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (seen, camera, drawn) = view.into_inner();
    let (Some(pipeline), Some(motion), Some(size)) = (
        cache.get_render_pipeline(pass.0),
        &seen.motion_vectors,
        camera.physical_viewport_size,
    ) else {
        return;
    };
    let share = drawn.0.as_dvec2() / size.as_dvec2();
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("shorten_motion"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: &motion.texture.default_view,
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load: LoadOp::Load,
                store: StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_render_pipeline(pipeline);
    pass.set_blend_constant(LinearRgba::rgb(share.x as f32, share.y as f32, 1.0));
    pass.draw(0..3, 0..1);
}

/// Makes a camera do it. Not for one that others draw over before it is whole. With `raw` DLSS also evens out what rays bring.
pub fn set(camera: &mut EntityCommands, upscaling: Upscaling, raw: bool) {
    camera.remove::<(Enlarged, ContrastAdaptiveSharpening)>();
    #[cfg(all(feature = "dlss", not(feature = "force_disable_dlss")))]
    camera.remove::<(
        dlss::Dlss<dlss::DlssSuperResolutionFeature>,
        dlss::Dlss<dlss::DlssRayReconstructionFeature>,
    )>();
    // Bevy 0.20 looks for the lamps at a place of the picture as if it were whole. In one cell from side to side and from
    // top to bottom they are found wherever that is.
    camera.insert(match upscaling.is_smaller() {
        true => ClusterConfig::XYZ {
            dimensions: uvec3(1, 1, 24),
            z_config: ClusterZConfig::default(),
            dynamic_resizing: false,
        },
        false => ClusterConfig::default(),
    });
    match upscaling {
        Upscaling::Off => {}
        Upscaling::Plain(fineness) => {
            let share = fineness.share();
            camera.insert((Enlarged { share }, ContrastAdaptiveSharpening::default()));
        }
        #[cfg(all(feature = "dlss", not(feature = "force_disable_dlss")))]
        Upscaling::Dlss(fineness) => {
            use dlss::DlssPerfQualityMode as Mode;
            let perf_quality_mode = match fineness {
                Fineness::Whole => Mode::Dlaa,
                Fineness::Quality => Mode::Quality,
                Fineness::Balanced => Mode::Balanced,
                Fineness::Performance => Mode::Performance,
                Fineness::UltraPerformance => Mode::UltraPerformance,
            };
            match raw {
                true => camera.insert(dlss::Dlss::<dlss::DlssRayReconstructionFeature> {
                    perf_quality_mode,
                    ..default()
                }),
                false => camera.insert(dlss::Dlss::<dlss::DlssSuperResolutionFeature> {
                    perf_quality_mode,
                    ..default()
                }),
            };
        }
        #[cfg(not(all(feature = "dlss", not(feature = "force_disable_dlss"))))]
        Upscaling::Dlss(_) => unreachable!("not possible in this engine, nor is it with raw {raw}"),
    }
}

#[cfg(all(feature = "dlss", not(feature = "force_disable_dlss")))]
pub use bevy::anti_alias::dlss;

/// What a project says of DLSS in its `dlss.json`, if it has one.
#[cfg(all(feature = "dlss", not(feature = "force_disable_dlss")))]
#[derive(Resource, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Setup {
    /// What NVIDIA knows the game by. The engine's own if it does not say.
    project: bevy::asset::uuid::Uuid,
    /// Whether it asks NVIDIA over the network for newer versions of DLSS when it starts.
    updates: bool,
    /// Whether it also evens out what `rays` bring, in place of our own way.
    rays: bool,
}

#[cfg(all(feature = "dlss", not(feature = "force_disable_dlss")))]
impl Default for Setup {
    fn default() -> Self {
        Self {
            project: bevy::asset::uuid::uuid!("369ae124-3b44-4508-a5d2-572fdc6e7e43"),
            updates: false,
            rays: false,
        }
    }
}

#[cfg(all(feature = "dlss", not(feature = "force_disable_dlss")))]
impl Setup {
    /// Before the renderer starts, and so before there is a log.
    pub fn read(project: &std::path::Path) -> Self {
        const FILE: &str = "dlss.json";
        // `locus package` looks for it in the program.
        eprintln!("{}", locus_project::WITH_DLSS);
        let Ok(text) = std::fs::read_to_string(project.join(FILE)) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_else(|error| {
            eprintln!("{FILE}:{error}; DLSS goes by its defaults");
            Self::default()
        })
    }

    pub fn id(&self) -> dlss::DlssProjectId {
        dlss::DlssProjectId(self.project)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_cannot_be_done_has_something_in_its_place() {
        use Fineness::*;
        use Upscaling::*;
        let table = [
            (Off, false, Off),
            (Plain(Whole), true, Off),
            (Plain(Balanced), true, Plain(Balanced)),
            (Dlss(Whole), false, Off),
            (Dlss(Performance), false, Plain(Performance)),
            (Dlss(Performance), true, Dlss(Performance)),
            (Dlss(Whole), true, Dlss(Whole)),
        ];
        for (asked, dlss, done) in table {
            assert_eq!(asked.possible(dlss), done, "{asked:?}");
        }
        assert!(!Dlss(Whole).is_smaller() && Dlss(Quality).is_smaller());
    }
}
