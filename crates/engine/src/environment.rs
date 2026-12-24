//! What is around a scene and how its cameras take it in: the sky, which also gives light, the exposure and the edges.

use bevy::anti_alias::smaa::{Smaa, SmaaPreset};
use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::camera::{Exposure, Hdr};
use bevy::core_pipeline::Skybox;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::light::{DirectionalLightShadowMap, EnvironmentMapLight};
use bevy::pbr::ScreenSpaceAmbientOcclusion;
use bevy::prelude::*;
use bevy::render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection};

use crate::ids::SceneId;

/// The world around the scene, for all its cameras. One entity has it; without one the scene has the default.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Environment {
    /// How bright a place the cameras are set for, as photographers count it (EV at ISO 100): 15 for full sun, 11 for the
    /// default sun, 7 for a room. One more makes the picture half as bright.
    pub exposure: f32,
    /// The sky's colour overhead and at the horizon, and that of the ground under it.
    pub sky: Color,
    pub horizon: Color,
    pub ground: Color,
    /// How bright the sky is, in candela a square metre. It lights the scene from all sides.
    pub brightness: f32,
    pub tone: Tone,
    /// 1 leaves them as they are.
    pub contrast: f32,
    pub saturation: f32,
    /// Darkens corners and creases, where less of the sky gets to.
    pub occlusion: bool,
    pub edges: Edges,
}

/// How more light than a screen can show is brought down to it.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Tone {
    /// Colours stay as they were painted; only the brightest give way.
    #[default]
    Natural,
    /// Strong contrast and deep shadows.
    Film,
    /// Little contrast, and bright colours turn pale.
    Soft,
}

/// How edges are made smooth.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Edges {
    /// As they are drawn, in steps.
    Off,
    /// Smooths the steps in each finished picture.
    #[default]
    Smooth,
    /// Takes the pictures before into account as well: the smoothest, but fast things can leave a trace.
    Temporal,
    /// Draws edges four times as fine. No occlusion with it.
    Multisampled,
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            exposure: 11.0,
            sky: Color::srgb(0.3, 0.52, 0.88),
            horizon: Color::srgb(0.7, 0.83, 0.96),
            ground: Color::srgb(0.32, 0.3, 0.28),
            brightness: 1200.0,
            tone: Tone::default(),
            contrast: 1.0,
            saturation: 1.0,
            occlusion: true,
            edges: Edges::default(),
        }
    }
}

pub fn check_environment(around: &mut Environment) -> Result<(), String> {
    let right = around.brightness >= 0.0 && around.contrast >= 0.0 && around.saturation >= 0.0;
    right
        .then_some(())
        .ok_or("brightness, contrast and saturation are 0 or more".into())
}

/// What the cameras have now, and the picture of its sky.
#[derive(Resource, Default)]
struct Shown(Option<(Environment, Handle<Image>)>);

pub fn plugin(app: &mut App) {
    // The sky is the light from all sides.
    app.insert_resource(GlobalAmbientLight::NONE)
        .insert_resource(DirectionalLightShadowMap { size: 4096 })
        .init_resource::<Shown>()
        .add_systems(PostUpdate, surround);
}

fn surround(
    around: Query<(&SceneId, &Environment)>,
    cameras: Query<(Entity, &Camera, Has<Hdr>), With<Camera3d>>,
    mut shown: ResMut<Shown>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    let first = around.iter().min_by_key(|(id, _)| id.0);
    let wanted = first.map(|(_, around)| around.clone()).unwrap_or_default();
    let is_new = shown.0.as_ref().is_none_or(|(now, _)| *now != wanted);
    if is_new {
        let light = EnvironmentMapLight::hemispherical_gradient(
            &mut images,
            wanted.sky,
            wanted.horizon,
            wanted.ground,
        );
        shown.0 = Some((wanted, light.diffuse_map));
    }
    let Some((around, sky)) = &shown.0 else {
        return;
    };
    for (camera, view, is_done) in &cameras {
        if is_done && !is_new {
            continue;
        }
        let samples = match around.edges {
            Edges::Multisampled => Msaa::Sample4,
            Edges::Off | Edges::Smooth | Edges::Temporal => Msaa::Off,
        };
        // The gizmo's camera draws over the picture of another, and only into one of the same kind. That picture is
        // finished: tones are not to be mapped twice.
        if view.order > 0 {
            (commands.entity(camera))
                .insert((Hdr, samples, Tonemapping::None))
                .entry::<Camera>()
                .and_modify(|mut view| view.clear_color = ClearColorConfig::None);
            continue;
        }
        let section = ColorGradingSection {
            contrast: around.contrast,
            ..default()
        };
        let mut camera = commands.entity(camera);
        camera
            .remove::<(Smaa, TemporalAntiAliasing, ScreenSpaceAmbientOcclusion)>()
            .insert((
                Hdr,
                Exposure {
                    ev100: around.exposure,
                },
                match around.tone {
                    Tone::Natural => Tonemapping::KhronosPbrNeutral,
                    Tone::Film => Tonemapping::AcesFitted,
                    Tone::Soft => Tonemapping::AgX,
                },
                ColorGrading {
                    global: ColorGradingGlobal {
                        post_saturation: around.saturation,
                        ..default()
                    },
                    shadows: section,
                    midtones: section,
                    highlights: section,
                },
                Skybox {
                    image: Some(sky.clone()),
                    brightness: around.brightness,
                    ..default()
                },
                EnvironmentMapLight {
                    diffuse_map: sky.clone(),
                    specular_map: sky.clone(),
                    intensity: around.brightness,
                    ..default()
                },
                samples,
            ));
        match around.edges {
            Edges::Smooth => {
                camera.insert(Smaa {
                    preset: SmaaPreset::Ultra,
                });
            }
            Edges::Temporal => {
                camera.insert(TemporalAntiAliasing::default());
            }
            Edges::Off | Edges::Multisampled => {}
        }
        if around.occlusion && around.edges != Edges::Multisampled {
            camera.insert(ScreenSpaceAmbientOcclusion::default());
        }
    }
}
