//! What is around a scene and how its cameras take it in: the sky, which also gives light, the exposure and the edges.

use std::path::Path;

use bevy::anti_alias::smaa::{Smaa, SmaaPreset};
use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::camera::{Exposure, Hdr};
use bevy::core_pipeline::Skybox;
use bevy::core_pipeline::prepass::{
    DeferredPrepass, DepthPrepass, MotionVectorPrepass, NormalPrepass,
};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::image::ImageSampler;
use bevy::light::atmosphere::ScatteringMedium;
use bevy::light::cluster::GlobalClusterSettings;
use bevy::light::{
    Atmosphere, AtmosphereEnvironmentMapLight, CascadeShadowConfigBuilder,
    DirectionalLightShadowMap, EnvironmentMapLight, GeneratedEnvironmentMapLight,
    ShadowFilteringMethod,
};
use bevy::pbr::{AtmosphereSettings, ContactShadows, ScreenSpaceAmbientOcclusion};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::camera::{MipBias, TemporalJitter};
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor,
    TextureViewDimension,
};
use bevy::render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection};
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use half::f16;
use rayon::prelude::*;

use crate::cameras::{self, Alone};
use crate::ids::SceneId;
use crate::script::{Project, inside};
use crate::upscale::{self, Upscaling};

/// Whether the GPU is that of a phone, for which some of it is too much. An emulator counts as one.
const PHONE: bool = cfg!(target_os = "android");

/// The world around the scene, for all its cameras. One entity has it; without one the scene has the default.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Environment {
    /// How bright a place the cameras are set for, as photographers count it (EV at ISO 100): 15 for full sun, 11 for the
    /// default sun, 7 for a room. One more makes the picture half as bright.
    pub exposure: f32,
    /// It also lights the scene, from all sides.
    pub sky: Sky,
    /// How bright the sky is, in candela a square metre. An `Atmosphere` is as bright as the sun makes it.
    pub brightness: f32,
    /// How far one sees through the air, in metres. With 0 nothing fades.
    pub sight: f32,
    /// Which way the wind blows and how fast, in metres a second. It moves what is `Cloth`, in gusts.
    pub wind: Vec3,
    /// How much bright things glow, from 0 to 1.
    pub bloom: f32,
    /// As far as this from the camera the sun throws shadows, in metres. The farther, the coarser they are.
    pub shadows: f32,
    pub tone: Tone,
    /// 1 leaves them as they are.
    pub contrast: f32,
    pub saturation: f32,
    /// Darkens corners and creases, where less of the sky gets to.
    pub occlusion: bool,
    /// Follows light by rays as it goes from thing to thing: a sunlit wall lights the room, a lamp the corner behind it, and
    /// under a roof there is less of the sky. For a desktop GPU with ray tracing; without one the scene is lit without them.
    pub rays: bool,
    pub edges: Edges,
    /// Draws the scene smaller than it is shown, where the GPU has too much to do.
    pub upscaling: Upscaling,
}

/// What is seen where nothing else is.
#[derive(Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
pub enum Sky {
    /// From the colour overhead over that at the horizon to that of the ground.
    Gradient {
        top: Color,
        horizon: Color,
        ground: Color,
    },
    /// A picture of all directions, twice as wide as high: an HDR, EXR, PNG or JPEG file in `assets/`. Its middle is to
    /// the front, along -Z.
    Picture(String),
    /// Air, as on earth. Where the DirectionalLight stands decides the time of day: low it makes a red evening, below the
    /// horizon a night.
    Atmosphere,
}

impl Default for Sky {
    fn default() -> Self {
        Self::Gradient {
            top: Color::srgb(0.3, 0.52, 0.88),
            horizon: Color::srgb(0.7, 0.83, 0.96),
            ground: Color::srgb(0.32, 0.3, 0.28),
        }
    }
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
    /// Takes the pictures before into account as well: the smoothest, but fast things can leave a trace. Shadows are softer,
    /// and lights with `contact_shadows_enabled` also have the small ones, such as under a shoe.
    Temporal,
    /// Draws edges four times as fine. No occlusion with it.
    Multisampled,
}

impl Edges {
    /// How they are made smooth, with what else is done to the picture.
    fn possible(self, has_rays: bool, upscaling: Upscaling) -> Self {
        match self {
            // It does that itself.
            _ if matches!(upscaling, Upscaling::Dlss(_)) => Self::Off,
            // The light is put on once for each pixel.
            Self::Multisampled if has_rays => Self::Smooth.possible(has_rays, upscaling),
            // What is made large has to be smooth before, and that only comes after.
            Self::Smooth if upscaling.is_smaller() && !has_rays => Self::Multisampled,
            Self::Smooth if upscaling.is_smaller() => Self::Temporal,
            other => other,
        }
    }
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            exposure: 11.0,
            sky: Sky::default(),
            brightness: 1200.0,
            sight: 0.0,
            wind: Vec3::ZERO,
            bloom: 0.05,
            shadows: 150.0,
            tone: Tone::default(),
            contrast: 1.0,
            saturation: 1.0,
            occlusion: true,
            rays: false,
            edges: Edges::default(),
            upscaling: Upscaling::default(),
        }
    }
}

pub fn check_environment(around: &mut Environment) -> Result<(), String> {
    let sizes = [
        around.brightness,
        around.contrast,
        around.saturation,
        around.sight,
    ];
    if sizes.iter().any(|size| *size < 0.0) {
        return Err("brightness, contrast, saturation and sight are 0 or more".into());
    }
    if !(0.0..=1.0).contains(&around.bloom) {
        return Err("bloom is from 0 to 1".into());
    }
    if around.shadows < 1.0 {
        return Err("shadows go at least 1 metre far".into());
    }
    match &around.sky {
        Sky::Picture(file) if !inside(Path::new(file)) => Err(
            "a sky's Picture is a file inside the project's assets directory, such as \"sky.exr\""
                .into(),
        ),
        _ => Ok(()),
    }
}

/// The same with what a phone's GPU can draw in time.
fn light(around: Environment) -> Environment {
    Environment {
        // Worked out anew for every picture.
        sky: match around.sky {
            Sky::Atmosphere => Sky::default(),
            sky => sky,
        },
        // Many passes over the whole picture, each of which such a GPU has to load and store.
        bloom: 0.0,
        occlusion: false,
        rays: false,
        // The one way that costs such a GPU little: it draws in tiles, and keeps the finer picture in them.
        edges: match around.edges {
            Edges::Off => Edges::Off,
            Edges::Smooth | Edges::Temporal | Edges::Multisampled => Edges::Multisampled,
        },
        // Fewer metres on a smaller map keep them about as fine.
        shadows: around.shadows.min(60.0),
        ..around
    }
}

/// The same for a camera that has one figure in its picture, on nothing. Each picture is for itself, so nothing is taken
/// from those before.
fn alone(around: Environment) -> Environment {
    Environment {
        // It would shine onto the nothing.
        bloom: 0.0,
        sight: 0.0,
        rays: false,
        upscaling: Upscaling::Off,
        edges: match around.edges {
            Edges::Temporal => Edges::Smooth,
            edges => edges,
        },
        ..around
    }
}

/// What not every GPU can. Said by what does it.
#[derive(Resource, Default)]
pub struct Can {
    pub rays: bool,
    pub dlss: bool,
    /// Whether DLSS also evens out what rays bring.
    pub rays_by_dlss: bool,
}

/// On a camera whose picture is lit by them.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Rays {
    /// From every second pixel both ways, and evened out by us.
    Smoothed,
    /// From every pixel, as they come: DLSS evens them out.
    Raw,
}

/// What it takes to draw what things are first and the light on them later.
type InTwoSteps = (
    DepthPrepass,
    NormalPrepass,
    MotionVectorPrepass,
    DeferredPrepass,
);

/// What the cameras have now.
#[derive(Resource, Default)]
pub struct Shown {
    around: Option<Environment>,
    /// The sky's picture, of six sides.
    cube: Handle<Image>,
    /// The light from all sides, unless the GPU makes it from the picture.
    light: Handle<Image>,
    /// The colour of far things, as bright as the sky is there.
    horizon: LinearRgba,
    /// The one `Atmosphere` there is is made.
    has_air: bool,
    /// A sky that is on its way.
    coming: Option<(Environment, Task<Result<Dome, String>>)>,
}

/// A picture of all directions, as the renderer takes it.
struct Dome {
    cube: Image,
    /// The mean at the horizon.
    horizon: Vec3,
    /// The means above and below it.
    halves: [Vec3; 2],
}

/// Room in the two lists that say which lights reach which part of a view. What has no room is dark there, in rectangles
/// with hard edges, until Bevy has grown the list some frames later, and every new camera, as that of a screenshot, begins
/// over. Bevy's own 1024 and 65536 are full with 40 lamps of the default range in a corridor; these hold some 400, at 8 MB
/// of video memory a view, and Bevy says in the log when even they are too small.
const LIGHT_SLICES: usize = 1 << 14;
const LIGHT_INDICES: usize = 1 << 21;

fn make_room_for_lights(settings: Option<ResMut<GlobalClusterSettings>>) {
    if let Some(mut settings) = settings
        && let Some(lists) = &mut settings.gpu_clustering
    {
        lists.initial_z_slice_list_capacity = LIGHT_SLICES;
        lists.initial_index_list_capacity = LIGHT_INDICES;
    }
}

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, make_room_for_lights);
    // The sky is the light from all sides.
    app.insert_resource(GlobalAmbientLight::NONE)
        .insert_resource(DirectionalLightShadowMap {
            size: if PHONE { 2048 } else { 4096 },
        })
        .init_resource::<Shown>()
        .init_resource::<Can>()
        .add_systems(
            PostUpdate,
            (
                (choose, surround.after(cameras::choose)).chain(),
                tint_haze.after(TransformSystems::Propagate),
            ),
        );
}

/// The light that a place gets from the sky, in candela a square metre: the mean of all sides, or near enough.
pub fn from_all_sides(world: &mut World) -> Vec3 {
    let mut suns = world.query::<(&DirectionalLight, &GlobalTransform)>();
    let air = suns.iter(world).map(|(sun, place)| {
        let lux = sun.color.to_linear().to_vec3() * sun.illuminance;
        haze(lux, place.back().y)
    });
    let air: Vec3 = air.sum();
    let shown = world.resource::<Shown>();
    let Some(around) = &shown.around else {
        return Vec3::ZERO;
    };
    match &around.sky {
        Sky::Gradient {
            top,
            horizon,
            ground,
        } => {
            let sum: Vec3 = [top, horizon, ground]
                .map(|color| color.to_linear().to_vec3())
                .into_iter()
                .sum();
            sum / 3.0 * around.brightness
        }
        Sky::Picture(_) => shown.horizon.to_vec3() * around.brightness,
        Sky::Atmosphere => air,
    }
}

/// Whether the sky is the one that the scene asks for.
pub fn is_there(shown: &Shown) -> bool {
    shown.coming.is_none()
}

/// Gets the sky ready that the scene asks for. The one before stays until then.
fn choose(
    around: Query<(&SceneId, &Environment)>,
    project: Res<Project>,
    mut shown: ResMut<Shown>,
    mut images: ResMut<Assets<Image>>,
    mut mediums: ResMut<Assets<ScatteringMedium>>,
    mut commands: Commands,
) {
    let first = around.iter().min_by_key(|(id, _)| id.0);
    let mut wanted = first.map(|(_, around)| around.clone()).unwrap_or_default();
    // Someone is about to choose it.
    if wanted.sky == Sky::Picture(String::new()) {
        wanted.sky = Sky::default();
    }
    if PHONE {
        wanted = light(wanted);
    }
    let asked = (shown.coming.as_ref()).map_or(shown.around.as_ref(), |(coming, _)| Some(coming));
    if asked != Some(&wanted) {
        shown.coming = None;
        let known = shown.around.as_ref().map(|now| &now.sky);
        match &wanted.sky {
            Sky::Gradient {
                top,
                horizon,
                ground,
            } => {
                let light = EnvironmentMapLight::hemispherical_gradient(
                    &mut images,
                    *top,
                    *horizon,
                    *ground,
                );
                shown.cube = light.diffuse_map.clone();
                shown.light = light.diffuse_map;
                shown.horizon = horizon.to_linear();
            }
            Sky::Picture(file) if known != Some(&wanted.sky) => {
                let path = project.0.join("assets").join(file);
                let task = AsyncComputeTaskPool::get().spawn(async move { dome(&path) });
                shown.coming = Some((wanted, task));
                return;
            }
            Sky::Picture(_) => {}
            Sky::Atmosphere => {
                if !shown.has_air {
                    commands.spawn(Atmosphere::earth(mediums.add(ScatteringMedium::default())));
                    shown.has_air = true;
                }
            }
        }
        shown.around = Some(wanted);
        return;
    }
    let done = (shown.coming.as_mut()).and_then(|(_, task)| block_on(poll_once(task)));
    if let Some(done) = done {
        let (wanted, _) = shown.coming.take().expect("it is what is done");
        match done {
            Ok(dome) => {
                let [top, ground] = dome.halves.map(LinearRgba::from_vec3);
                let horizon = LinearRgba::from_vec3(dome.horizon);
                let light =
                    EnvironmentMapLight::hemispherical_gradient(&mut images, top, horizon, ground);
                shown.cube = images.add(dome.cube);
                shown.light = light.diffuse_map;
                shown.horizon = horizon;
            }
            Err(error) => error!("the sky is not shown: {error}"),
        }
        shown.around = Some(wanted);
    }
}

/// How bright far things are that the air hides, in candela a square metre, when the light comes from this high up. Bevy's
/// atmosphere is too thin to hide anything near, and does not say what its horizon looks like.
fn haze(lux: Vec3, up: f32) -> Vec3 {
    /// What the air of `ScatteringMedium::earth` takes of red, green and blue straight up.
    const LOST: Vec3 = Vec3::new(0.06, 0.14, 0.27);
    // How many times as much air is on the way of a low light (Kasten and Young, 1989).
    let degrees = up.asin().to_degrees().max(-1.0);
    let air = 1.0 / (up.max(0.0) + 0.50572 * (degrees + 6.07995).powf(-1.6364));
    let through = (-LOST * air).exp();
    // Drops send light to all sides: that of the sun, and what the sky has made of the rest.
    let from_sky = (1.0 - through) * up.max(0.0).sqrt();
    let day = smoothstep(-0.1, 0.05, up);
    lux * (through + from_sky) / (4.0 * std::f32::consts::PI) * day
}

fn smoothstep(from: f32, to: f32, at: f32) -> f32 {
    let part = ((at - from) / (to - from)).clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

/// Gives the haze of an atmosphere the light of the sun as it stands now.
fn tint_haze(
    shown: Res<Shown>,
    suns: Query<(&DirectionalLight, &GlobalTransform)>,
    mut fogs: Query<(&mut DistanceFog, &Exposure)>,
) {
    if shown
        .around
        .as_ref()
        .is_none_or(|around| around.sky != Sky::Atmosphere)
    {
        return;
    }
    let light = suns.iter().map(|(sun, place)| {
        let lux = sun.color.to_linear().to_vec3() * sun.illuminance;
        haze(lux, place.back().y)
    });
    let light: Vec3 = light.sum();
    for (mut fog, exposure) in &mut fogs {
        let color = LinearRgba::from_vec3(light * exposure.exposure()).into();
        if fog.color != color {
            fog.color = color;
        }
    }
}

/// Reads a picture of all directions and draws it on the six sides of a cube.
fn dome(path: &Path) -> Result<Dome, String> {
    let failed = |error: String| format!("{}: {error}", path.display());
    let picture = image::open(path)
        .map_err(|error| failed(error.to_string()))?
        .to_rgb32f();
    let (width, height) = picture.dimensions();
    if width != height * 2 {
        return Err(failed(format!(
            "a picture of all directions is twice as wide as high, not {width} by {height}"
        )));
    }
    let texel = |x: i64, y: i64| {
        let (x, y) = (x.rem_euclid(width.into()), y.clamp(0, height as i64 - 1));
        Vec3::from(picture.get_pixel(x as u32, y as u32).0)
    };
    // A quarter turn fills one side.
    let side = (width / 4)
        .next_power_of_two()
        .clamp(64, if PHONE { 512 } else { 2048 });
    let seen = |towards: Vec3| {
        let around = towards.x.atan2(-towards.z) / std::f32::consts::TAU + 0.5;
        let down = towards.y.clamp(-1.0, 1.0).acos() / std::f32::consts::PI;
        let at = vec2(around * width as f32, down * height as f32) - 0.5;
        let (from, part) = (at.floor(), at - at.floor());
        let row = |y: i64| {
            let x = from.x as i64;
            texel(x, y).lerp(texel(x + 1, y), part.x)
        };
        row(from.y as i64).lerp(row(from.y as i64 + 1), part.y)
    };
    let texels: Vec<[f16; 4]> = (0..side * side * 6)
        .into_par_iter()
        .map(|index| {
            let [x, y] = [index % side, index / side % side]
                .map(|at| (at as f32 + 0.5) / side as f32 * 2.0 - 1.0);
            // The sides in the order and as the renderer looks at them, which has its cubes the other way round in Z.
            let towards = match index / (side * side) {
                0 => vec3(1.0, -y, x),
                1 => vec3(-1.0, -y, -x),
                2 => vec3(x, 1.0, -y),
                3 => vec3(x, -1.0, y),
                4 => vec3(x, -y, -1.0),
                _ => vec3(-x, -y, 1.0),
            };
            let light = seen(towards.normalize());
            // The sun itself can be brighter than these numbers go.
            let light = light.clamp(Vec3::ZERO, Vec3::splat(f16::MAX.to_f32()));
            [light.x, light.y, light.z, 1.0].map(f16::from_f32)
        })
        .collect();
    let horizon: Vec3 = (0..width as i64)
        .map(|x| texel(x, height as i64 / 2 - 1))
        .sum();
    // Rows near the poles are of less of the sky.
    let half = |rows: std::ops::Range<u32>| {
        let row = |y: u32| {
            let share = ((y as f32 + 0.5) / height as f32 * std::f32::consts::PI).sin();
            let sum: Vec3 = (0..width).map(|x| texel(x.into(), y.into())).sum();
            (sum / width as f32 * share, share)
        };
        let (light, shares) =
            (rows.map(row)).fold((Vec3::ZERO, 0.0), |all, row| (all.0 + row.0, all.1 + row.1));
        light / shares
    };
    Ok(Dome {
        halves: [half(0..height / 2), half(height / 2..height)],
        cube: cube(side, bytemuck::cast_slice(&texels).to_vec()),
        horizon: horizon / width as f32,
    })
}

fn cube(side: u32, texels: Vec<u8>) -> Image {
    let mut cube = Image::new(
        Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 6,
        },
        TextureDimension::D2,
        texels,
        TextureFormat::Rgba16Float,
        // Its size is asked for when it is made into light.
        default(),
    );
    cube.sampler = ImageSampler::linear();
    cube.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
    cube.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    cube
}

/// A camera that has it all.
#[derive(Component)]
struct Surrounded;

/// All of the sky that a camera can have, but for `AtmosphereEnvironmentMapLight`, which takes more along when it goes.
type OfSky = (
    Skybox,
    EnvironmentMapLight,
    GeneratedEnvironmentMapLight,
    AtmosphereSettings,
    DistanceFog,
    Bloom,
);

fn surround(
    cameras: Query<(Entity, &Camera, Has<Surrounded>, Has<Alone>), With<Camera3d>>,
    suns: Query<Entity, With<DirectionalLight>>,
    new_suns: Query<Entity, Added<DirectionalLight>>,
    shown: Res<Shown>,
    can: Res<Can>,
    mut last: Local<Option<Environment>>,
    mut commands: Commands,
) {
    let Some(around) = &shown.around else {
        return;
    };
    let is_new = last.as_ref() != Some(around);
    if is_new {
        if matches!(around.upscaling, Upscaling::Dlss(_)) && !can.dlss {
            warn_once!(
                "there is no DLSS, which `upscaling` of the Environment asks for: it takes an RTX GPU and an engine built with its feature `dlss`. The picture is made large in the plain way"
            );
        }
        if around.rays && !can.rays {
            warn_once!(
                "this GPU can't follow rays, which `rays` of the Environment asks for: the scene is lit without them"
            );
        }
        *last = Some(around.clone());
    }
    let shadows = CascadeShadowConfigBuilder {
        first_cascade_far_bound: around.shadows / 15.0,
        maximum_distance: around.shadows,
        num_cascades: if PHONE { 2 } else { 4 },
        ..default()
    };
    for sun in suns.iter().filter(|sun| is_new || new_suns.contains(*sun)) {
        commands.entity(sun).insert(shadows.build());
    }
    for (camera, view, is_done, is_alone) in &cameras {
        // Bevy's atmosphere ends the program when only cameras have one that draw nothing.
        if !view.is_active {
            if is_done {
                (commands.entity(camera))
                    .remove::<(Surrounded, AtmosphereEnvironmentMapLight)>()
                    .remove::<OfSky>();
            }
            continue;
        }
        if is_done && !is_new {
            continue;
        }
        commands.entity(camera).insert(Surrounded);
        let around = match is_alone {
            true => &alone(around.clone()),
            false => around,
        };
        let has_rays = around.rays && can.rays;
        let upscaling = around.upscaling.possible(can.dlss);
        let has_dlss = matches!(upscaling, Upscaling::Dlss(_));
        let edges = around.edges.possible(has_rays, upscaling);
        let samples = match edges {
            Edges::Multisampled => Msaa::Sample4,
            _ => Msaa::Off,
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
            .remove::<(Smaa, TemporalAntiAliasing, TemporalJitter, MipBias)>()
            .remove::<ScreenSpaceAmbientOcclusion>()
            .remove::<(ContactShadows, Rays, InTwoSteps)>()
            .remove::<AtmosphereEnvironmentMapLight>()
            .remove::<OfSky>()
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
                samples,
                // Taken away, the renderer would go on with the last.
                ShadowFilteringMethod::Gaussian,
            ));
        let cube = &shown.cube;
        match around.sky {
            Sky::Picture(_) if !PHONE => {
                camera.insert(GeneratedEnvironmentMapLight {
                    environment_map: cube.clone(),
                    intensity: around.brightness,
                    ..default()
                });
            }
            // To make light from a picture takes six storage textures at once, which many phones do not have.
            Sky::Gradient { .. } | Sky::Picture(_) => {
                camera.insert(EnvironmentMapLight {
                    diffuse_map: shown.light.clone(),
                    specular_map: shown.light.clone(),
                    intensity: around.brightness,
                    ..default()
                });
            }
            Sky::Atmosphere => {
                camera.insert((
                    AtmosphereSettings::default(),
                    AtmosphereEnvironmentMapLight::default(),
                ));
            }
        }
        if around.sky != Sky::Atmosphere && !is_alone {
            camera.insert(Skybox {
                image: Some(cube.clone()),
                brightness: around.brightness,
                ..default()
            });
        }
        if around.sight > 0.0 {
            // Fog is mixed in when the camera's exposure is already taken into account.
            let bright = around.brightness
                * Exposure {
                    ev100: around.exposure,
                }
                .exposure();
            camera.insert(DistanceFog {
                color: (shown.horizon * bright).with_alpha(1.0).into(),
                falloff: FogFalloff::from_visibility(around.sight),
                ..default()
            });
        }
        if around.bloom > 0.0 {
            camera.insert(Bloom {
                intensity: around.bloom,
                ..Bloom::NATURAL
            });
        }
        let raw = has_rays && has_dlss && can.rays_by_dlss;
        if has_rays {
            let rays = if raw { Rays::Raw } else { Rays::Smoothed };
            camera.insert((rays, InTwoSteps::default()));
        }
        upscale::set(&mut camera, upscaling, raw);
        if has_dlss {
            // It evens out noise as `Temporal` does.
            camera.insert(ShadowFilteringMethod::Temporal);
        }
        match edges {
            Edges::Smooth => {
                camera.insert(Smaa {
                    preset: SmaaPreset::Ultra,
                });
            }
            Edges::Temporal => {
                // Both draw with noise that changes, which only this makes smooth. Contact shadows are of the lights that ask.
                camera.insert((
                    TemporalAntiAliasing::default(),
                    ShadowFilteringMethod::Temporal,
                ));
                if !upscaling.is_smaller() {
                    camera.insert(ContactShadows::default());
                }
            }
            Edges::Off | Edges::Multisampled => {}
        }
        if around.occlusion && samples == Msaa::Off && !upscaling.is_smaller() {
            camera.insert(ScreenSpaceAmbientOcclusion::default());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::upscale::Fineness;

    #[test]
    fn edges_are_smooth_before_the_picture_is_made_large() {
        use Edges::*;
        let small = Upscaling::Plain(Fineness::Performance);
        let table = [
            (Smooth, false, Upscaling::Off, Smooth),
            (Smooth, false, small, Multisampled),
            (Smooth, true, small, Temporal),
            (Temporal, false, small, Temporal),
            (Multisampled, true, Upscaling::Off, Smooth),
            (Multisampled, true, small, Temporal),
            (Off, true, small, Off),
            (Smooth, false, Upscaling::Dlss(Fineness::Whole), Off),
        ];
        for (asked, has_rays, upscaling, done) in table {
            assert_eq!(asked.possible(has_rays, upscaling), done, "{asked:?}");
        }
    }

    #[test]
    fn a_phone_gets_the_light_kind_of_everything_heavy() {
        let heavy = Environment {
            exposure: 14.0,
            sky: Sky::Atmosphere,
            bloom: 0.3,
            occlusion: true,
            edges: Edges::Temporal,
            ..default()
        };
        let light = light(heavy);
        assert_eq!(light.exposure, 14.0);
        assert_eq!(light.sky, Sky::default());
        assert_eq!((light.bloom, light.occlusion), (0.0, false));
        assert_eq!(light.edges, Edges::Multisampled);
        assert_eq!(super::light(light.clone()), light);
    }

    /// The sides in the renderer's order, each with what is painted in that direction.
    #[test]
    fn a_picture_of_all_directions_goes_on_the_right_sides() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sky.exr");
        // Left to right: back, left, front, right, back; white above, black below.
        let picture = image::Rgb32FImage::from_fn(64, 32, |x, y| {
            let color = match (y, (x + 8) / 16 % 4) {
                (0..8, _) => [3.0, 3.0, 3.0],
                (24.., _) => [0.0, 0.0, 0.0],
                (_, 0) => [1.0, 1.0, 0.0],
                (_, 1) => [1.0, 0.0, 0.0],
                (_, 2) => [0.0, 1.0, 0.0],
                _ => [0.0, 0.0, 9.0],
            };
            image::Rgb(color)
        });
        picture.save(&path).unwrap();
        let dome = dome(&path).unwrap();
        let texels: Vec<[f16; 4]> = bytemuck::pod_collect_to_vec(dome.cube.data.as_ref().unwrap());
        let side = dome.cube.width() as usize;
        let middle = |face: usize| texels[(face * side + side / 2) * side + side / 2];
        let sides = [
            [0.0, 0.0, 9.0],
            [1.0, 0.0, 0.0],
            [3.0, 3.0, 3.0],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
        ];
        for (face, expected) in sides.into_iter().enumerate() {
            let [r, g, b, _] = middle(face).map(f16::to_f32);
            assert_eq!([r, g, b], expected, "side {face}");
        }
        assert!((dome.horizon - vec3(0.5, 0.5, 2.25)).length() < 0.01);
        let [top, ground] = dome.halves;
        assert!(top.x > dome.horizon.x && ground.x < dome.horizon.x);
        image::Rgb32FImage::new(9, 9).save(&path).unwrap();
        assert!(super::dome(&path).is_err_and(|error| error.contains("twice as wide")));
    }
}
