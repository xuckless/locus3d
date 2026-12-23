//! Renders offscreen with Vulkan and saves screenshots to `shots/`.
//! `cargo run --example shots -- pinned` or `-- free`

use std::time::Duration;

use avian3d::prelude::*;
use bevy::{
    app::ScheduleRunnerPlugin,
    camera::RenderTarget,
    prelude::*,
    render::{
        RenderPlugin,
        render_resource::TextureFormat,
        settings::{Backends, WgpuSettings},
        view::screenshot::{Screenshot, save_to_disk},
    },
    time::TimeUpdateStrategy,
};
use ragdoll::*;

enum Cue {
    Shot(&'static str),
    Hit(Vec3),
}

const PINNED: &[(u32, Cue)] = &[
    (270, Cue::Shot("1-loop-a")),
    (330, Cue::Shot("2-loop-b")),
    (360, Cue::Hit(Vec3::new(150.0, 0.0, -100.0))),
    (368, Cue::Shot("3-hit")),
    (480, Cue::Shot("4-recovered")),
];
const FREE: &[(u32, Cue)] = &[
    (30, Cue::Shot("1-falling")),
    (420, Cue::Shot("2-lying")),
    (421, Cue::Hit(Vec3::new(40.0, 120.0, 0.0))),
    (450, Cue::Shot("3-hit")),
    (720, Cue::Shot("4-recovered")),
];

#[derive(Resource)]
struct Plan {
    name: &'static str,
    pelvis: Pelvis,
    cues: &'static [(u32, Cue)],
    view: Handle<Image>,
    next: usize,
}

fn main() {
    let free = std::env::args().any(|a| a == "free");
    let (name, cues, pelvis) = if free {
        ("free", FREE, Pelvis::Free)
    } else {
        ("pinned", PINNED, Pelvis::Pinned)
    };
    App::new()
        .add_plugins((
            DefaultPlugins.set(RenderPlugin {
                render_creation: WgpuSettings {
                    backends: Some(Backends::VULKAN),
                    ..default()
                }
                .into(),
                // Otherwise the first frames draw nothing while pipelines build.
                synchronous_pipeline_compilation: true,
                ..default()
            }),
            ScheduleRunnerPlugin::run_loop(Duration::ZERO),
            PhysicsPlugins::default(),
            RagdollPlugin,
        ))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(TimeUpdateStrategy::FixedTimesteps(1))
        .insert_resource(SubstepCount(SUBSTEPS))
        .insert_resource(Rig::new(pelvis, if free { 0.0 } else { 1.0 }))
        .insert_resource(Plan {
            name,
            pelvis,
            cues,
            view: Handle::default(),
            next: 0,
        })
        .add_systems(PostStartup, dress)
        .add_systems(Update, play)
        .run();
}

fn dress(
    mut commands: Commands,
    spawned: Res<Spawned>,
    mut plan: ResMut<Plan>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let skin = materials.add(Color::srgb(0.85, 0.6, 0.4));
    let other = materials.add(Color::srgb(0.35, 0.55, 0.85));
    for (i, bone) in SKELETON.iter().enumerate() {
        // Right side in a second colour, so left and right can be told apart.
        let material = if bone.name.ends_with("_r") {
            &other
        } else {
            &skin
        };
        commands.entity(spawned.bones[i]).insert((
            Mesh3d(meshes.add(Capsule3d::new(bone.radius, bone.length))),
            MeshMaterial3d(material.clone()),
        ));
    }
    if plan.pelvis == Pelvis::Free {
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(20.0, 1.0, 20.0))),
            MeshMaterial3d(materials.add(Color::srgb(0.3, 0.35, 0.3))),
            Transform::from_xyz(0.0, -0.5, 0.0),
        ));
    }
    plan.view = images.add(Image::new_target_texture(
        960,
        720,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    let (eye, look) = match plan.pelvis {
        Pelvis::Pinned => (Vec3::new(2.0, 1.8, 2.6), Vec3::new(0.0, 1.0, 0.0)),
        Pelvis::Free => (Vec3::new(3.4, 2.8, 1.4), Vec3::new(0.0, 0.1, -0.5)),
    };
    commands.spawn((
        Camera3d::default(),
        RenderTarget::Image(plan.view.clone().into()),
        Transform::from_translation(eye).looking_at(look, Vec3::Y),
    ));
    commands.spawn((
        DirectionalLight::default(),
        Transform::from_xyz(2.0, 5.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn play(
    mut commands: Commands,
    mut plan: ResMut<Plan>,
    ticks: Res<Ticks>,
    spawned: Res<Spawned>,
    mut forces: Query<Forces>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some((tick, cue)) = plan.cues.get(plan.next) else {
        // Give the last capture time to be read back and written.
        if ticks.0 > plan.cues.last().expect("cues").0 + 60 {
            exit.write(AppExit::Success);
        }
        return;
    };
    if ticks.0 < *tick {
        return;
    }
    match cue {
        Cue::Shot(label) => {
            let path = format!(
                "{}/shots/{}-{label}.png",
                env!("CARGO_MANIFEST_DIR"),
                plan.name
            );
            commands
                .spawn(Screenshot::image(plan.view.clone()))
                .observe(save_to_disk(path));
        }
        Cue::Hit(impulse) => {
            forces
                .get_mut(spawned.bones[TORSO])
                .expect("torso")
                .apply_linear_impulse(*impulse);
        }
    }
    plan.next += 1;
}
