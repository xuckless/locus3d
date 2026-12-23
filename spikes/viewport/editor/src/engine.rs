//! The engine as the editor sees it: a child process on a socket. Its frames go straight into a `LiveImage` from the
//! socket's thread; what the interface has to know comes as an `EngineNews`.

use std::{
    collections::VecDeque,
    env, io,
    os::fd::OwnedFd,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        mpsc::{self, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use futures_channel::mpsc::UnboundedSender;
use parallax::gpui::{
    DevicePixels, LiveImage, LiveImageDmabuf, LiveImageDmabufPlane, LiveImageFrame, size,
};
use viewport_wire::{Input, Layout, Socket, ToEditor, ToEngine};

pub enum EngineNews {
    /// About once a second while frames come.
    Frames {
        per_second: f32,
        size: (u32, u32),
    },
    Picked(Option<String>),
    /// The process is gone; how it ended, for a person.
    Ended(String),
}

/// Inputs no frame has reflected yet: their numbers and when they were sent.
type Unanswered = Arc<Mutex<VecDeque<(u64, Instant)>>>;

/// A running engine. Dropping it asks the process to quit; it also quits by itself when the socket closes.
pub struct Engine {
    pub pid: u32,
    to_engine: Sender<ToEngine>,
    unanswered: Unanswered,
    next_seq: u64,
}

impl Engine {
    /// Starts the engine binary beside this one. Its frames show in `picture`.
    pub fn start(picture: LiveImage, news: UnboundedSender<EngineNews>) -> io::Result<Self> {
        let (socket, theirs) = Socket::pair()?;
        let child = Command::new(env::current_exe()?.with_file_name("viewport-engine"))
            .stdin(Stdio::from(theirs))
            .spawn()?;
        let pid = child.id();
        let socket = Arc::new(socket);
        let (to_engine, outbox) = mpsc::channel();
        let unanswered = Unanswered::default();
        // Sends wait here when the engine is stuck, never on the interface's thread.
        let writer = socket.clone();
        thread::spawn(move || {
            for message in outbox {
                if writer.send(&message, &[]).is_err() {
                    return;
                }
            }
        });
        let reader = Reader {
            picture,
            news,
            to_engine: to_engine.clone(),
            unanswered: unanswered.clone(),
        };
        thread::spawn(move || reader.run(&socket, child));
        Ok(Self {
            pid,
            to_engine,
            unanswered,
            next_seq: 1,
        })
    }

    pub fn input(&mut self, input: Input) {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.unanswered
            .lock()
            .unwrap()
            .push_back((seq, Instant::now()));
        // Fails when the process has just ended, which the reader reports.
        let _ = self.to_engine.send(ToEngine::Input { seq, input });
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.to_engine.send(ToEngine::Quit);
    }
}

/// The engine's buffers, until a resize brings others.
struct Ring {
    id: u32,
    size: (u32, u32),
    fourcc: u32,
    modifier: u64,
    buffers: Vec<(OwnedFd, Layout)>,
}

/// Gives a buffer back to the engine when the picture and the GPU are done with it.
struct Lease {
    to_engine: Sender<ToEngine>,
    ring: u32,
    slot: usize,
}

impl Drop for Lease {
    fn drop(&mut self) {
        let _ = self.to_engine.send(ToEngine::Release {
            ring: self.ring,
            slot: self.slot,
        });
    }
}

struct Reader {
    picture: LiveImage,
    news: UnboundedSender<EngineNews>,
    to_engine: Sender<ToEngine>,
    unanswered: Unanswered,
}

impl Reader {
    fn run(self, socket: &Socket, mut child: Child) {
        let lost = self.read(socket).err();
        self.picture.clear();
        if lost.is_some() {
            // It speaks, but not our language: there is no going on with it.
            let _ = child.kill();
        }
        let ended = match (lost, child.wait()) {
            (Some(error), _) => format!("Stopped: {error}"),
            (None, Ok(status)) => format!("It ended with {status}"),
            (None, Err(error)) => format!("It ended, and how is unknown: {error}"),
        };
        let _ = self.news.unbounded_send(EngineNews::Ended(ended));
    }

    /// Until the engine closes the socket.
    fn read(&self, socket: &Socket) -> io::Result<()> {
        let mut current: Option<Ring> = None;
        let (mut frames, mut since) = (0, Instant::now());
        while let Some((message, fds)) = socket.receive()? {
            match message {
                ToEditor::Ring {
                    ring,
                    width,
                    height,
                    fourcc,
                    modifier,
                    layouts,
                } => {
                    if fds.len() != layouts.len() {
                        return Err(io::Error::other("a ring without its buffers"));
                    }
                    current = Some(Ring {
                        id: ring,
                        size: (width, height),
                        fourcc,
                        modifier,
                        buffers: fds.into_iter().zip(layouts).collect(),
                    });
                }
                ToEditor::Frame {
                    ring,
                    slot,
                    input_seq,
                    finish_us,
                } => {
                    let Some(current) = current.as_ref().filter(|current| current.id == ring)
                    else {
                        continue;
                    };
                    self.show(current, slot)?;
                    self.answer(input_seq, finish_us);
                    frames += 1;
                    let elapsed = since.elapsed();
                    if frames == 1 || elapsed >= Duration::from_secs(1) {
                        let _ = self.news.unbounded_send(EngineNews::Frames {
                            per_second: frames as f32 / elapsed.as_secs_f32(),
                            size: current.size,
                        });
                        (frames, since) = (1, Instant::now());
                    }
                }
                ToEditor::Picked { cube } => {
                    let _ = self.news.unbounded_send(EngineNews::Picked(cube));
                }
            }
        }
        Ok(())
    }

    fn show(&self, ring: &Ring, slot: usize) -> io::Result<()> {
        let (fd, layout) = (ring.buffers.get(slot))
            .ok_or_else(|| io::Error::other("a frame in no buffer of the ring"))?;
        let plane = LiveImageDmabufPlane {
            fd: fd.try_clone()?,
            offset: layout.offset,
            stride: layout.stride,
        };
        let (width, height) = ring.size;
        let dmabuf = LiveImageDmabuf::new(
            size(DevicePixels(width as i32), DevicePixels(height as i32)),
            ring.fourcc,
            ring.modifier,
            vec![plane],
        );
        let lease = Lease {
            to_engine: self.to_engine.clone(),
            ring: ring.id,
            slot,
        };
        self.picture
            .show(LiveImageFrame::from_dmabuf(dmabuf, Box::new(lease)));
        Ok(())
    }

    /// The measurements (README.md): a line a frame, and a line for each input this frame is the first to reflect.
    fn answer(&self, input_seq: u64, finish_us: u64) {
        log::debug!(target: "measure", "finish_us {finish_us}");
        let mut unanswered = self.unanswered.lock().unwrap();
        while let Some((_, sent)) = unanswered.pop_front_if(|(seq, _)| *seq <= input_seq) {
            log::debug!(target: "measure", "input_us {}", sent.elapsed().as_micros());
        }
    }
}
