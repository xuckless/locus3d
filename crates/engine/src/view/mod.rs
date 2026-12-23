//! The engine's side of the editor's viewport: frames go out as shared GPU memory, the pointer, the keys
//! and the size come in. They go on through Bevy's window and input messages, so neither the editing tools nor a game can
//! tell the panel from a window.

mod dmabuf;
mod export;
mod ring;

use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use bevy::camera::RenderTarget;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::{MouseButtonInput, MouseMotion, MouseScrollUnit, MouseWheel};
use bevy::input::touch::TouchPhase;
use bevy::input::{ButtonState, InputSystems};
use bevy::prelude::*;
use bevy::window::{CursorMoved, PrimaryWindow, WindowResized};
use locus_view::{Button, Input, Socket, ToEditor, ToEngine};

use crate::cameras::Canvas;
use crate::input::named;
use crate::picture;
use export::{ExportPlugin, Viewport};
use ring::SlotEvent;

/// The most pixels a side: what every GPU we run on can hold.
const WIDEST: u32 = 8192;

/// How often the editor hears that the process lives.
const BEAT: Duration = Duration::from_millis(500);

/// Frames and ticks begun: a long `Step` runs many ticks in one frame.
#[derive(Resource, Clone, Default)]
struct Progress(Arc<AtomicU64>);

/// The end of the connection to the editor that started this process.
pub struct Editor(Arc<Socket>);

pub use dmabuf::vulkan_settings;

impl Editor {
    /// The editor gives us the socket as stdin.
    pub fn from_stdin() -> io::Result<Self> {
        Socket::from_stdin().map(|socket| Self(Arc::new(socket)))
    }

    /// Tells the editor that the engine takes commands.
    pub fn ready(&self) -> io::Result<()> {
        self.0.send(&ToEditor::Ready, &[])
    }

    /// Shows the view in the editor and listens to it. After `EnginePlugin`.
    pub fn attach(&self, app: &mut App) {
        let (inbox_sender, inbox) = mpsc::channel();
        let (news_sender, news) = mpsc::channel();
        let (socket, releases) = (self.0.clone(), news_sender.clone());
        thread::spawn(move || {
            loop {
                let sent = match socket.receive() {
                    Ok(Some((ToEngine::Release { ring, slot }, _))) => {
                        releases.send((ring, slot, SlotEvent::Released)).is_ok()
                    }
                    Ok(Some((message, _))) => inbox_sender.send(message).is_ok(),
                    gone => {
                        if let Err(error) = gone {
                            error!("the editor's socket: {error}");
                        }
                        // Without the editor nobody could end us.
                        let _ = inbox_sender.send(ToEngine::Quit);
                        false
                    }
                };
                if !sent {
                    return;
                }
            }
        });
        let (progress, socket) = (Progress::default(), self.0.clone());
        let begun = progress.0.clone();
        thread::spawn(move || {
            loop {
                let progress = begun.load(Ordering::Relaxed);
                // The editor is gone; the reader sees the same and quits.
                if socket.send(&ToEditor::Beat { progress }, &[]).is_err() {
                    return;
                }
                thread::sleep(BEAT);
            }
        });
        let RenderTarget::Image(canvas) = &app.world().resource::<Canvas>().0 else {
            unreachable!("without a window the view is an image");
        };
        let image = canvas.handle.clone();
        app.insert_resource(Viewport {
            image,
            input_seq: 0,
        })
        .insert_resource(FromEditor {
            messages: Mutex::new(inbox),
            waiting: VecDeque::new(),
            pointer: None,
        })
        .insert_resource(progress)
        .add_systems(First, begin)
        .add_systems(FixedFirst, begin)
        .add_plugins(ExportPlugin {
            socket: self.0.clone(),
            news: Mutex::new(Some((news_sender, news))),
        })
        .add_systems(PreUpdate, listen.before(InputSystems));
    }
}

#[derive(Resource)]
struct FromEditor {
    messages: Mutex<Receiver<ToEngine>>,
    /// Heard and not yet passed on.
    waiting: VecDeque<ToEngine>,
    /// Where the pointer was last. The window forgets it outside of the picture, where a drag may go on.
    pointer: Option<Vec2>,
}

fn begin(progress: Res<Progress>) {
    progress.0.fetch_add(1, Ordering::Relaxed);
}

/// Passes on what the editor sent, as a window would.
fn listen(world: &mut World) {
    world.resource_scope(|world, mut from: Mut<FromEditor>| {
        let FromEditor {
            messages,
            waiting,
            pointer,
        } = &mut *from;
        waiting.extend(messages.get_mut().unwrap().try_iter());
        let mut passed = 0;
        while let Some(message) = waiting.pop_front() {
            let ToEngine::Input { seq, input } = message else {
                // Releases go straight to the exporter, so this is Quit.
                world.write_message(AppExit::Success);
                return;
            };
            // What is under the pointer is worked out once a frame. So a press gets a frame of its own, or it would hit
            // what was under the pointer before it moved there; and a quick click would be no press at all.
            let is_button = matches!(input, Input::PointerButton { .. });
            if is_button && passed > 0 {
                waiting.push_front(ToEngine::Input { seq, input });
                return;
            }
            pass(world, &input, pointer);
            world.resource_mut::<Viewport>().input_seq = seq;
            passed += 1;
            if is_button {
                return;
            }
        }
    });
}

fn pass(world: &mut World, input: &Input, pointer: &mut Option<Vec2>) {
    let mut windows = world.query_filtered::<(Entity, &mut Window), With<PrimaryWindow>>();
    let (window, mut state) = windows.single_mut(world).expect("the window in name");
    let button_state = |pressed: bool| match pressed {
        true => ButtonState::Pressed,
        false => ButtonState::Released,
    };
    match input {
        Input::Resize { width, height } => {
            let size = uvec2(*width, *height).clamp(UVec2::ONE, UVec2::splat(WIDEST));
            state.resolution.set_physical_resolution(size.x, size.y);
            let image = world.resource::<Viewport>().image.clone();
            if let Some(mut image) = world.resource_mut::<Assets<Image>>().get_mut(&image) {
                *image = picture::canvas(size);
            }
            world.write_message(WindowResized {
                window,
                width: size.x as f32,
                height: size.y as f32,
            });
        }
        Input::PointerMove { x, y } => move_to(world, vec2(*x, *y), pointer),
        Input::PointerButton {
            button,
            x,
            y,
            pressed,
        } => {
            move_to(world, vec2(*x, *y), pointer);
            world.write_message(MouseButtonInput {
                button: match button {
                    Button::Left => MouseButton::Left,
                    Button::Middle => MouseButton::Middle,
                    Button::Right => MouseButton::Right,
                },
                state: button_state(*pressed),
                window,
            });
        }
        Input::Wheel { lines } => {
            world.write_message(MouseWheel {
                unit: MouseScrollUnit::Line,
                x: 0.0,
                y: *lines,
                window,
                phase: TouchPhase::Moved,
            });
        }
        Input::Key { code, key, pressed } => {
            let Some(key_code) = named(code) else {
                return warn!("the editor sent a key with no such place: {code}");
            };
            let logical_key = named(key).unwrap_or_else(|| Key::Character(key.as_str().into()));
            let text = match &logical_key {
                Key::Character(text) if *pressed => Some(text.clone()),
                Key::Space if *pressed => Some(" ".into()),
                _ => None,
            };
            world.write_message(KeyboardInput {
                key_code,
                logical_key,
                state: button_state(*pressed),
                text,
                repeat: false,
                window,
            });
        }
    }
}

fn move_to(world: &mut World, position: Vec2, pointer: &mut Option<Vec2>) {
    let mut windows = world.query_filtered::<(Entity, &mut Window), With<PrimaryWindow>>();
    let (window, mut state) = windows.single_mut(world).expect("the window in name");
    let delta = pointer
        .replace(position)
        .map(|from| position - from)
        .filter(|delta| *delta != Vec2::ZERO);
    state.set_cursor_position(Some(position));
    if let Some(delta) = delta {
        world.write_message(MouseMotion { delta });
    }
    world.write_message(CursorMoved {
        window,
        position,
        delta,
    });
}
