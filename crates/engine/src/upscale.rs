//! Draws the scene smaller than it is shown, which spares the GPU, and makes the picture large again: by ourselves, or by
//! NVIDIA's DLSS where the engine was built with it (`DLSS.md`).

use bevy::anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening;
use bevy::asset::embedded_asset;
use bevy::camera::MainPassResolutionOverride;
use bevy::core_pipeline::Core3dSystems;
use bevy::core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin};
use bevy::ecs::schedule::ScheduleConfigs;
use bevy::ecs::system::{BoxedSystem, EntityCommands};
use bevy::light::cluster::{ClusterConfig, ClusterZConfig};
use bevy::prelude::*;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::ShaderType;
use bevy::render::sync_world::RenderEntity;
use bevy::render::{Extract, ExtractSchedule, RenderApp};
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
    /// From the picture alone, and sharpened: for every GPU.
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
        system.in_set(Core3dSystems::EarlyPostProcess)
    }
}

pub struct UpscalePlugin;

impl Plugin for UpscalePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "enlarge.wesl");
        app.add_plugins(FullscreenMaterialPlugin::<Enlarged>::default());
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.add_systems(ExtractSchedule, shrink);
        }
    }

    #[cfg(all(feature = "dlss", not(feature = "force_disable_dlss")))]
    fn finish(&self, app: &mut App) {
        let can = (app.world()).contains_resource::<dlss::DlssSuperResolutionSupported>();
        app.world_mut().resource_mut::<Can>().dlss = can;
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

/// Makes a camera do it. Not for one that others draw over before it is whole.
pub fn set(camera: &mut EntityCommands, upscaling: Upscaling) {
    camera.remove::<(Enlarged, ContrastAdaptiveSharpening)>();
    #[cfg(all(feature = "dlss", not(feature = "force_disable_dlss")))]
    camera.remove::<dlss::Dlss>();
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
            camera.insert(dlss::Dlss::<dlss::DlssSuperResolutionFeature> {
                perf_quality_mode: match fineness {
                    Fineness::Whole => Mode::Dlaa,
                    Fineness::Quality => Mode::Quality,
                    Fineness::Balanced => Mode::Balanced,
                    Fineness::Performance => Mode::Performance,
                    Fineness::UltraPerformance => Mode::UltraPerformance,
                },
                ..default()
            });
        }
        #[cfg(not(all(feature = "dlss", not(feature = "force_disable_dlss"))))]
        Upscaling::Dlss(_) => unreachable!("not possible in this engine"),
    }
}

#[cfg(all(feature = "dlss", not(feature = "force_disable_dlss")))]
pub use bevy::anti_alias::dlss;

/// What NVIDIA knows the engine by.
#[cfg(all(feature = "dlss", not(feature = "force_disable_dlss")))]
pub fn project() -> dlss::DlssProjectId {
    dlss::DlssProjectId(bevy::asset::uuid::uuid!(
        "369ae124-3b44-4508-a5d2-572fdc6e7e43"
    ))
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
