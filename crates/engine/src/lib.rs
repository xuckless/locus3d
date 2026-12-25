//! The engine: Bevy and Avian set up the way every locus3d process runs them, and the commands that drive it.

// What only the tools need is left standing, rather than marked piece by piece.
#![cfg_attr(not(feature = "tools"), allow(dead_code, unused_imports))]

pub mod action;
mod afar;
#[cfg(target_os = "android")]
mod android;
pub mod animation;
pub mod author;
pub mod behaviour;
pub mod bones;
mod brush;
mod cameras;
mod catch;
pub mod cells;
pub mod character;
pub mod cloth;
mod cooked;
pub mod data_file;
pub mod edit;
pub mod effect;
pub mod environment;
pub mod execute;
pub mod feet;
mod film;
pub mod follow;
mod gizmo;
mod graph;
mod ids;
mod input;
pub mod instance;
pub mod interface;
pub mod jiggle;
pub mod kit;
pub mod levels;
mod look;
pub mod making;
pub mod material;
pub mod mind;
mod mode;
pub mod model;
pub mod nav;
pub mod origin;
#[cfg(feature = "tools")]
pub mod pack;
mod picture;
pub mod player;
mod pointer;
pub mod preview;
mod program;
pub mod ragdoll;
#[cfg(not(target_os = "android"))]
mod rays;
mod replay;
mod saves;
pub mod scene;
mod schema;
pub mod script;
pub mod senses;
pub mod server;
pub mod shape;
pub mod shots;
pub mod signal;
mod solids;
pub mod sound;
mod strike;
pub mod terrain;
pub mod timeline;
mod touch;
pub mod trust;
#[cfg(any(test, target_os = "android"))]
mod unpack;
mod upscale;
#[cfg(feature = "tools")]
pub mod view;
mod words;

use std::time::{Duration, Instant};

use avian3d::prelude::{PhysicsInterpolationPlugin, PhysicsPlugins, RigidBody};
use bevy::app::PluginsState;
use bevy::asset::UnapprovedPathMode;
use bevy::camera::RenderTarget;
use bevy::gilrs::GilrsPlugin;
use bevy::gltf::GltfPlugin;
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::settings::{Backends, RenderCreation, WgpuSettings};
use bevy::window::{ExitCondition, WindowResolution};
use bevy::winit::WinitPlugin;

use animation::{Animation, AnimationState};
use author::{Author, Authored};
use behaviour::{Behaviour, Thoughts};
use cells::{Cell, Cells};
use character::{Character, Stance, Steer};
use cloth::Cloth;
use cloth::hair::Hair;
use effect::Effect;
use environment::Environment;
use execute::Inbox;
use feet::{Feet, Footing};
use follow::{Follow, Orbit};
use graph::AnimationGraph;
use instance::Instance;
use interface::{Bar, Button, Label, Menu, Panel, Pin, Slider};
use jiggle::Jiggle;
use kit::Socket;
use material::Material;
use mind::{Dialogue, Persona};
use model::Model;
use nav::walk::{Navigator, Route};
use nav::{NavArea, NavLink, Navmesh};
use ragdoll::Ragdoll;
use script::{Project, Script};
use senses::{Noticed, Presence, Senses};
use shape::{Joint, Lens, Mass, Shape, Solid, Surface, Trigger};
use shots::{Shots, Showing};
use signal::Connections;
use sound::Sound;
use terrain::Terrain;
use terrain::scatter::{self, Scatter};
use timeline::{Passed, Timeline};

/// Simulation ticks per second; rendering runs at its own rate.
pub const TICK_HZ: f64 = 60.0;
/// Frames a second without a window, whose screen would set the pace.
const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);
/// Of the picture without a window.
const HEADLESS_SIZE: (u32, u32) = (1280, 720);

/// Where the engine is seen.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// In a window of its own.
    Window,
    /// In the editor, which gets the frames as shared GPU memory (`view`).
    Editor,
    /// Nowhere, but pictures can be taken. Needs a Vulkan driver, if only a software one, and no display server.
    Headless,
    /// Nowhere and without a GPU: everything but pictures.
    NoGpu,
}

pub struct EnginePlugin {
    pub screen: Screen,
}

impl Plugin for EnginePlugin {
    fn build(&self, app: &mut App) {
        let gpu = self.screen != Screen::NoGpu;
        // The project is the directory the engine is started in, wherever the engine itself is.
        let project = std::env::current_dir().unwrap_or_default();
        let gpu = WgpuSettings {
            // Vulkan only: one backend to prove everywhere (AGENTS.md, Decisions).
            backends: gpu.then_some(Backends::VULKAN),
            ..default()
        };
        #[cfg(target_os = "android")]
        let gpu = android::modest(gpu);
        #[cfg(target_os = "android")]
        android::read_unpacked(app, &project);
        let plugins = DefaultPlugins
            .set(RenderPlugin {
                render_creation: RenderCreation::Automatic(gpu.into()),
                // Without an audience a hitch disturbs nobody, and every picture is to be complete.
                synchronous_pipeline_compilation: self.screen == Screen::Headless,
                ..default()
            })
            .set(AssetPlugin {
                file_path: project.join("assets").to_string_lossy().into_owned(),
                // Models are named by their whole path, and name the pictures beside them by theirs.
                unapproved_path_mode: UnapprovedPathMode::Allow,
                ..default()
            })
            .set(LogPlugin {
                custom_layer: server::log_layer,
                ..default()
            })
            .disable::<GltfPlugin>()
            .add_after::<GltfPlugin>(cooked::CookedPlugin);
        let plugins = match self.screen {
            Screen::Window => plugins,
            // A window in name only: it holds the size and the pointer, so the game finds them where it always does.
            Screen::Editor | Screen::Headless | Screen::NoGpu => plugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        resolution: WindowResolution::new(HEADLESS_SIZE.0, HEADLESS_SIZE.1),
                        ..default()
                    }),
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .disable::<WinitPlugin>()
                // It shows each frame one frame later.
                .disable::<PipelinedRenderingPlugin>(),
        };
        let plugins = match self.screen {
            Screen::Window | Screen::Editor => plugins,
            // Nobody plays here, and a gamepad that lies about must not disturb a playtest.
            Screen::Headless | Screen::NoGpu => plugins.disable::<GilrsPlugin>(),
        };
        #[cfg(feature = "tools")]
        if self.screen == Screen::Editor {
            app.insert_resource(view::vulkan_settings());
        }
        #[cfg(all(feature = "dlss", not(feature = "force_disable_dlss")))]
        let plugins = {
            let setup = upscale::Setup::read(&project);
            app.insert_resource(setup.id()).insert_resource(setup);
            match self.screen {
                // It looks for the renderer, which is not there.
                Screen::NoGpu => plugins.disable::<bevy::anti_alias::AntiAliasPlugin>(),
                _ => plugins,
            }
        };
        app.insert_resource(self.screen)
            .add_plugins(plugins)
            .add_plugins(
                PhysicsPlugins::default()
                    .with_collision_hooks::<ragdoll::Own>()
                    .set(PhysicsInterpolationPlugin::interpolate_all()),
            );
        if self.screen != Screen::Window {
            app.set_runner(run_paced);
        }
        let target = match self.screen {
            Screen::Window => RenderTarget::default(),
            Screen::Editor | Screen::Headless | Screen::NoGpu => {
                let image = picture::canvas(HEADLESS_SIZE.into());
                RenderTarget::Image(
                    app.world_mut()
                        .resource_mut::<Assets<Image>>()
                        .add(image)
                        .into(),
                )
            }
        };
        app.insert_resource(Project(project))
            .insert_resource(cameras::Canvas(target))
            .init_resource::<origin::Origin>()
            .init_resource::<ids::Ids>()
            .init_resource::<edit::History>()
            .init_resource::<look::Selection>()
            .init_resource::<scene::SceneFile>()
            .init_resource::<execute::Using>()
            .init_resource::<kit::Stepping>()
            .add_plugins((
                mode::plugin,
                (input::plugin, catch::plugin, touch::plugin),
                action::plugin,
                (shape::plugin, solids::plugin),
                character::plugin,
                (
                    cameras::plugin,
                    (shots::plugin, timeline::plugin),
                    environment::plugin,
                    upscale::UpscalePlugin,
                    terrain::plugin,
                ),
                (picture::plugin, film::plugin),
                (gizmo::plugin, brush::plugin),
                (
                    pointer::plugin,
                    nav::plugin,
                    senses::plugin,
                    behaviour::plugin,
                    mind::plugin,
                    making::plugin,
                ),
                execute::plugin,
                (script::plugin, trust::plugin, saves::plugin, replay::plugin),
                (interface::plugin, words::plugin, signal::plugin),
                (instance::plugin, cells::plugin),
                (
                    (model::plugin, bones::plugin, levels::plugin),
                    material::plugin,
                    animation::plugin,
                    (animation::pose::plugin, animation::posing::plugin),
                    feet::plugin,
                    preview::plugin,
                    (ragdoll::plugin, jiggle::plugin, cloth::plugin),
                    (effect::plugin, sound::plugin),
                ),
                server::plugin,
            ));
        #[cfg(not(target_os = "android"))]
        if self.screen != Screen::NoGpu {
            app.add_plugins(rays::RaysPlugin);
        }
        app.author::<Name>()
            .author_checked::<Transform>(shape::check_transform)
            .author::<Visibility>()
            .author::<Camera3d>()
            .author_checked::<Lens>(shape::check_lens)
            .author_checked::<Environment>(environment::check_environment)
            .author::<DirectionalLight>()
            .author::<PointLight>()
            .author::<SpotLight>()
            .author::<RigidBody>()
            .author_checked::<Solid>(shape::check_solid)
            .author_checked::<Mass>(shape::check_mass)
            .author_checked::<Joint>(shape::check_joint)
            .author_checked::<Trigger>(shape::check_trigger)
            .author_checked::<Shape>(shape::check_shape)
            .author::<Surface>()
            .author_checked::<Terrain>(terrain::check_terrain)
            .author_checked::<Scatter>(scatter::check_scatter)
            .author_checked::<Navmesh>(nav::check_navmesh)
            .author_checked::<NavArea>(nav::check_area)
            .author_checked::<NavLink>(nav::check_link)
            .author_checked::<Material>(material::check_component)
            .author_checked::<Effect>(effect::check_component)
            .author_checked::<Sound>(sound::check_component)
            .author_checked::<Model>(model::check_model)
            .author_checked::<Animation>(animation::check_animation)
            .author_checked::<AnimationGraph>(graph::check_component)
            .author::<AnimationState>()
            .author_checked::<Feet>(feet::check_feet)
            .author::<Footing>()
            .author_checked::<Jiggle>(jiggle::check_jiggle)
            .author_checked::<Cloth>(cloth::check_cloth)
            .author_checked::<Hair>(cloth::hair::check_hair)
            .author_checked::<Ragdoll>(ragdoll::check_ragdoll)
            .author_checked::<Character>(character::check_character)
            .author::<Steer>()
            .author::<Stance>()
            .author_checked::<Navigator>(nav::walk::check_navigator)
            .author::<Route>()
            .author_checked::<Senses>(senses::check_senses)
            .author_checked::<Presence>(senses::check_presence)
            .author::<Noticed>()
            .author_checked::<Behaviour>(behaviour::check_component)
            .author::<Thoughts>()
            .author_checked::<Persona>(mind::check_persona)
            .author::<Dialogue>()
            .author_checked::<Follow>(follow::check_follow)
            .author::<Orbit>()
            .author_checked::<Script>(script::check_script)
            .author::<Connections>()
            .author::<Socket>()
            .author_checked::<Shots>(shots::check_shots)
            .author::<Showing>()
            .author_checked::<Timeline>(timeline::check_timeline)
            .author::<Passed>()
            .author_checked::<Panel>(interface::check_panel)
            .author_checked::<Label>(interface::check_label)
            .author_checked::<Bar>(interface::check_bar)
            .author::<Button>()
            .author_checked::<Slider>(interface::check_slider)
            .author::<Menu>()
            .author::<Pin>()
            .author_checked::<Instance>(instance::check_instance)
            .author_checked::<Cells>(cells::check_cells)
            .author::<Cell>();
        app.register_required_components::<Camera3d, Lens>();
    }

    fn cleanup(&self, app: &mut App) {
        // When every plugin, also the game's, has registered its types.
        Authored::learn_what_comes_along(app.world_mut());
    }
}

/// Lets all plugins get ready, as an app that is run does first.
pub fn finish(app: &mut App) {
    while app.plugins_state() == PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
}

/// Runs the app at a steady pace, and at once when a command comes in: an agent that sends one after the other is not
/// held to one a frame.
fn run_paced(mut app: App) -> AppExit {
    finish(&mut app);
    let inbox = app.world().resource::<Inbox>().clone();
    loop {
        let start = Instant::now();
        app.update();
        if let Some(exit) = app.should_exit() {
            return exit;
        }
        inbox.wait(start + FRAME);
    }
}
