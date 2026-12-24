//! How long the engine takes for a frame, and how much memory: in a project's directory, `cargo run --release --workspace
//! --example speed -- <commands.jsonl> [width height]`. The file has one command a line, which make the scene and may play
//! it. Every frame waits for the GPU, so a window, which draws one frame while it works out the next, is faster than this.
//! Run by hand, on a machine that does nothing else.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bevy::diagnostic::{DiagnosticsStore, EntityCountDiagnosticsPlugin};
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::render_resource::{Extent3d, PollType};
use bevy::render::renderer::RenderDevice;
use bevy::window::PrimaryWindow;
use locus_engine::execute::Inbox;
use locus_engine::{EnginePlugin, Screen};
use locus_protocol::Command;
use serde_json::json;

const LONG: Duration = Duration::from_secs(8);
/// Shaders are made and copies given back in the meantime.
const WARM: Duration = Duration::from_secs(6);

fn carry_out(app: &mut App, command: Command) {
    let answer = Arc::new(Mutex::new(None));
    let told = answer.clone();
    let caller = Box::new(move |answer| *told.lock().unwrap() = Some(answer));
    (app.world().resource::<Inbox>()).push(0, command.clone(), None, caller);
    while answer.lock().unwrap().is_none() {
        app.update();
    }
    if let Some(Err(error)) = answer.lock().unwrap().take() {
        panic!("{command:?}: {error}");
    }
}

fn size(app: &mut App, width: u32, height: u32) {
    let world = app.world_mut();
    let mut windows = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
    let mut window = windows.single_mut(world).expect("one in name");
    let was = window.physical_size();
    (window.resolution).set_physical_resolution(width, height);
    let mut images = world.resource_mut::<Assets<Image>>();
    let view = (images.iter()).find(|(_, image)| image.size() == was);
    let view = view.expect("the view is a picture").0;
    let extent = Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    images.get_mut(view).expect("just seen").resize(extent);
}

/// The time of a frame in milliseconds: that of the CPU, and with what the GPU took after it.
fn frame(app: &mut App) -> [f64; 2] {
    let start = Instant::now();
    app.update();
    let cpu = start.elapsed();
    let device = app.sub_app(RenderApp).world().resource::<RenderDevice>();
    let all = PollType::Wait {
        submission_index: None,
        timeout: None,
    };
    device.poll(all).expect("a GPU that answers");
    [cpu, start.elapsed()].map(|time| time.as_secs_f64() * 1000.0)
}

/// In MB, by its name in /proc/self/status.
fn memory(name: &str) -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").expect("Linux");
    let line = status.lines().find_map(|line| line.strip_prefix(name));
    let number = line.and_then(|line| line.split_whitespace().next()?.parse::<u64>().ok());
    number.expect("a number of kB") / 1000
}

fn main() {
    let mut args = std::env::args().skip(1);
    let commands = std::fs::read_to_string(args.next().expect("a file of commands"));
    let sizes: Vec<u32> = args.map(|size| size.parse().expect("a number")).collect();
    let [width, height] = sizes[..].try_into().unwrap_or([1920, 1080]);
    let mut app = App::new();
    app.add_plugins(EnginePlugin {
        screen: Screen::Editor,
    })
    .add_plugins(EntityCountDiagnosticsPlugin::default());
    locus_engine::finish(&mut app);
    app.update();
    size(&mut app, width, height);
    let start = Instant::now();
    for line in commands.expect("it can be read").lines() {
        carry_out(&mut app, serde_json::from_str(line).expect(line));
    }
    // Until all that is loaded and made in the background is there.
    let look = json!({"do": "look"});
    carry_out(&mut app, serde_json::from_value(look).expect("a command"));
    let there = start.elapsed().as_secs_f64();
    let start = Instant::now();
    while start.elapsed() < WARM {
        frame(&mut app);
    }
    let start = Instant::now();
    let mut frames = Vec::new();
    while start.elapsed() < LONG {
        frames.push(frame(&mut app));
    }
    let sorted = |which: usize| {
        let mut times: Vec<f64> = frames.iter().map(|frame| frame[which]).collect();
        times.sort_by(f64::total_cmp);
        times
    };
    let (cpu, all) = (sorted(0), sorted(1));
    let at = |times: &[f64], part: f64| times[((times.len() - 1) as f64 * part) as usize];
    let mean = all.iter().sum::<f64>() / all.len() as f64;
    let device = app.sub_app(RenderApp).world().resource::<RenderDevice>();
    let report = (device.wgpu_device().generate_allocator_report()).expect("Vulkan");
    let entities = (app.world().resource::<DiagnosticsStore>())
        .get(&EntityCountDiagnosticsPlugin::ENTITY_COUNT)
        .and_then(|count| count.value());
    let result = json!({
        "size": [width, height],
        "entities": entities,
        "there_after_s": there,
        "fps": 1000.0 / mean,
        "ms": {"mean": mean, "half": at(&all, 0.5), "99%": at(&all, 0.99), "worst": at(&all, 1.0)},
        "cpu_ms": {"half": at(&cpu, 0.5), "99%": at(&cpu, 0.99)},
        "ram_mb": {"now": memory("VmRSS:"), "most": memory("VmHWM:")},
        "gpu_mb": {"used": report.total_allocated_bytes / 1_000_000, "reserved": report.total_reserved_bytes / 1_000_000},
    });
    println!("SPEED {result}");
}
