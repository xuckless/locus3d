//! Hand-run: edit-to-running time and the cost of one update with 10,000 enemies, for each script
//! file given. The first row has no script, so subtract it.

use bevy::{prelude::*, time::TimeUpdateStrategy};
use locus_scripting::{ScriptEvent, ScriptLog, ScriptPlugin};
use std::{fs, path::PathBuf, time::Duration, time::Instant};

#[derive(Component, Reflect, Default)]
#[reflect(Component, Default)]
struct Enemy;

const WARM_UP: usize = 300;
const TICKS: usize = 200;

fn main() {
    let scripts = std::env::args_os()
        .skip(1)
        .map(|path| Some(fs::canonicalize(path).unwrap()));
    for script in std::iter::once(None).chain(scripts) {
        measure(script);
    }
}

fn measure(script: Option<PathBuf>) {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        ScriptPlugin(script.iter().cloned().collect()),
    ))
    .insert_resource(TimeUpdateStrategy::FixedTimesteps(1))
    .register_type::<Enemy>()
    .register_type::<Transform>();
    app.world_mut()
        .spawn_batch((0..10_000).map(|i| (Enemy, Transform::from_xyz(i as f32, 0.0, 0.0))));
    let start = Instant::now();
    app.update();
    while script.is_some() && app.world().resource::<ScriptLog>().0.is_empty() {
        app.update();
        std::thread::sleep(Duration::from_micros(100));
    }
    let loaded = start.elapsed();
    for event in &app.world().resource::<ScriptLog>().0 {
        assert!(matches!(event, ScriptEvent::Loaded(_)), "{event:?}");
    }
    for _ in 0..WARM_UP {
        app.update();
    }
    let mut times: Vec<_> = (0..TICKS)
        .map(|_| {
            let start = Instant::now();
            app.update();
            start.elapsed()
        })
        .collect();
    times.sort();
    let name = script
        .as_ref()
        .and_then(|s| s.file_name()?.to_str())
        .unwrap_or("(none)");
    println!(
        "{name:<12} source to running {loaded:>10.1?}, update median {:>9.1?}, min {:>9.1?}, max {:>9.1?}",
        times[TICKS / 2],
        times[0],
        times[TICKS - 1]
    );
}
