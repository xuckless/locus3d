//! Hand-run: what one tick over 10,000 transforms costs through wasvy 0.0.11 and its JSON codec.

use bevy::{prelude::*, time::TimeUpdateStrategy};
use std::{path::Path, process::Command, time::Instant};
use wasvy::prelude::*;
use wit_component::ComponentEncoder;

const TICKS: usize = 50;

fn main() {
    let guest = Path::new(env!("CARGO_MANIFEST_DIR")).join("guest");
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/wasvy-guest");
    let built = Command::new("cargo")
        .args([
            "build",
            "--release",
            "--target=wasm32-unknown-unknown",
            "--target-dir",
        ])
        .arg(&target)
        .current_dir(&guest)
        .status()
        .unwrap();
    assert!(built.success());
    let module =
        std::fs::read(target.join("wasm32-unknown-unknown/release/wasvy_guest.wasm")).unwrap();
    let component = ComponentEncoder::default()
        .validate(true)
        .module(&module)
        .unwrap()
        .encode()
        .unwrap();
    std::fs::write(target.join("drift.wasm"), component).unwrap();

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        bevy::log::LogPlugin::default(),
        AssetPlugin {
            file_path: target.canonicalize().unwrap().to_str().unwrap().into(),
            ..default()
        },
        ModLoaderPlugin::default(),
    ))
    .insert_resource(TimeUpdateStrategy::FixedTimesteps(1))
    .register_type::<Transform>()
    .add_systems(Startup, |mut commands: Commands, mut mods: Mods| {
        commands.spawn_batch((0..10_000).map(|i| Transform::from_xyz(i as f32, 0.0, 0.0)));
        mods.load("drift.wasm");
    });
    app.finish();
    app.cleanup();

    let moved = |app: &mut App| {
        let world = app.world_mut();
        world
            .query::<&Transform>()
            .iter(world)
            .filter(|t| t.translation.z > 0.0)
            .count()
    };
    while moved(&mut app) == 0 {
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let mut times: Vec<_> = (0..TICKS)
        .map(|_| {
            let start = Instant::now();
            app.update();
            start.elapsed()
        })
        .collect();
    times.sort();
    println!(
        "{} transforms moved; update median {:?}, min {:?}, max {:?}",
        moved(&mut app),
        times[TICKS / 2],
        times[0],
        times[TICKS - 1]
    );
}
