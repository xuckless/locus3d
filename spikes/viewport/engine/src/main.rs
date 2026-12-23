//! The engine process: a Bevy app with no window. Frames go to the editor as dmabufs, input comes from it as messages.
//! The editor starts it with the socket as stdin, and it quits when that closes.

mod dmabuf;
mod export;
mod ring;
mod scene;

use std::{
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

use bevy::{
    app::ScheduleRunnerPlugin,
    prelude::*,
    render::{
        RenderPlugin,
        pipelined_rendering::PipelinedRenderingPlugin,
        settings::{Backends, RenderCreation, WgpuSettings},
    },
    window::ExitCondition,
    winit::WinitPlugin,
};
use export::ExportPlugin;
use ring::SlotEvent;
use viewport_wire::{Socket, ToEngine};

/// Frames a second, unless `VIEWPORT_HZ` says otherwise (for measuring).
const HZ: f64 = 60.;

fn main() -> AppExit {
    let socket = match Socket::from_stdin() {
        Ok(socket) => Arc::new(socket),
        Err(error) => {
            eprintln!("the editor starts the engine, with its socket as stdin: {error}");
            return AppExit::from_code(2);
        }
    };
    let hz = std::env::var("VIEWPORT_HZ")
        .ok()
        .and_then(|hz| hz.parse().ok())
        .unwrap_or(HZ);
    let (inbox_sender, inbox) = mpsc::channel();
    let (news_sender, news) = mpsc::channel();
    let (reader, releases) = (socket.clone(), news_sender.clone());
    thread::spawn(move || {
        loop {
            let sent = match reader.receive() {
                Ok(Some((ToEngine::Release { ring, slot }, _))) => {
                    releases.send((ring, slot, SlotEvent::Released)).is_ok()
                }
                Ok(Some((message, _))) => inbox_sender.send(message).is_ok(),
                gone => {
                    if let Err(error) = gone {
                        eprintln!("the editor's socket: {error}");
                    }
                    let _ = inbox_sender.send(ToEngine::Quit);
                    false
                }
            };
            if !sent {
                return;
            }
        }
    });

    App::new()
        .add_plugins((
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .set(RenderPlugin {
                    render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                        backends: Some(Backends::VULKAN),
                        ..default()
                    })),
                    ..default()
                })
                .disable::<WinitPlugin>()
                // It shows each frame one frame later.
                .disable::<PipelinedRenderingPlugin>(),
            ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(1. / hz)),
            ExportPlugin {
                socket: socket.clone(),
                news: Mutex::new(Some((news_sender, news))),
            },
        ))
        .add_plugins(scene::plugin(socket, inbox))
        .run()
}
