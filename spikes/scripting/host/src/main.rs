//! A headless Bevy app with ten enemies, running the script files given as arguments.
//! Edit a script while it runs.

use bevy::{app::ScheduleRunnerPlugin, prelude::*};
use locus_scripting::{ScriptEvent, ScriptLog, ScriptPlugin};
use std::{fs, time::Duration};

#[derive(Component, Reflect, Default)]
#[reflect(Component, Default)]
struct Enemy;

fn main() {
    let paths = std::env::args_os()
        .skip(1)
        .map(|path| fs::canonicalize(path).expect("script exists"));
    App::new()
        .add_plugins(MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(Duration::from_millis(16))))
        .add_plugins(ScriptPlugin(paths.collect()))
        .register_type::<Enemy>()
        .register_type::<Transform>()
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn_batch((0..10).map(|i| (Enemy, Transform::from_xyz(i as f32, 0.0, 0.0))));
        })
        .add_systems(Update, (print_log, print_enemies))
        .run();
}

fn print_log(mut log: ResMut<ScriptLog>) {
    for event in log.0.drain(..) {
        match event {
            ScriptEvent::Loaded(path) => println!("loaded {}", path.display()),
            ScriptEvent::Said(_, level, message) => println!("{level:?}: {message}"),
            ScriptEvent::Failed(error) => println!("FAILED {error}"),
        }
    }
}

fn print_enemies(
    time: Res<Time>,
    mut next: Local<f32>,
    enemies: Query<(Entity, &Transform), With<Enemy>>,
) {
    if time.elapsed_secs() >= *next {
        *next += 1.0;
        let first = enemies.iter().min_by_key(|(entity, _)| *entity);
        println!(
            "{} enemies, first {:?}",
            enemies.iter().len(),
            first.map(|(e, t)| (e, t.translation))
        );
    }
}
