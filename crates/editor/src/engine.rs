//! The engine as a process: started with the view socket as its stdin, spoken to by commands on its own socket. Its
//! frames go straight into a `LiveImage` from the view's thread; what the interface has to know comes as `News`.
//! Nothing here blocks the caller. Ported from spikes/viewport/editor/src/engine.rs.

use std::{
    ffi::OsStr,
    fs::File,
    io,
    os::{
        fd::OwnedFd,
        unix::{fs::FileExt, process::ExitStatusExt},
    },
    path::Path,
    process::{Child, ExitStatus, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use futures_channel::{mpsc::UnboundedSender, oneshot};
use locus_protocol::{Client, ClientError, Command, Event, Reply, engine_socket};
use locus_view::{Input, Layout, Socket, ToEditor, ToEngine};
use parallax::gpui::{
    DevicePixels, LiveImage, LiveImageDmabuf, LiveImageDmabufPlane, LiveImageFrame, size,
};

#[derive(Debug)]
pub enum News {
    Ready,
    /// Frames a second, about once a second while they come.
    Rate(f32),
    Event(Event),
    /// The process is gone; how it ended, for a person.
    Gone(String),
}

pub type Answer = Result<Reply, ClientError>;

/// A command, the gesture it belongs to (`Request::gesture`), and who waits for its answer.
type Ask = (Command, Option<u64>, oneshot::Sender<Answer>);

/// DRM's "no modifier known". A ring that says so is plain memory with BGRA rows, not a dmabuf: the stand-in engine
/// (examples/stand-in.rs) has no GPU to share from.
const PLAIN_MEMORY: u64 = 0x00ff_ffff_ffff_ffff;

/// How long the process may take to exit once it has closed the view.
const EXIT_GRACE: Duration = Duration::from_secs(2);

/// Threads here share only plain values, which a panic in one can't leave half made.
fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A running engine. Dropping it asks the process to quit; it also quits by itself when the view closes.
pub struct Engine {
    view: Sender<ToEngine>,
    asks: Sender<Ask>,
    heard: Arc<Mutex<Instant>>,
    child: Arc<Mutex<Child>>,
    next_seq: u64,
}

impl Engine {
    /// Starts `binary` on `scene`. Its frames show in `picture`; each news carries `run`, so those of an earlier process
    /// can be told apart.
    pub fn start(
        binary: &Path,
        scene: Option<&Path>,
        picture: LiveImage,
        run: u32,
        news: UnboundedSender<(u32, News)>,
    ) -> io::Result<Self> {
        let (socket, theirs) = Socket::pair()?;
        let child = std::process::Command::new(binary)
            .arg("--view")
            .args(scene.map(AsRef::<OsStr>::as_ref))
            .stdin(Stdio::from(theirs))
            .spawn()?;
        let pid = child.id();
        let socket = Arc::new(socket);
        let child = Arc::new(Mutex::new(child));
        let heard = Arc::new(Mutex::new(Instant::now()));
        let (view, outbox) = mpsc::channel();
        // Sends wait here when the engine is stuck, never on the interface's thread.
        let writer = socket.clone();
        thread::spawn(move || {
            for message in outbox {
                if writer.send(&message, &[]).is_err() {
                    return;
                }
            }
        });
        let tell = move |what| {
            // Fails when the editor is closing.
            let _ = news.unbounded_send((run, what));
        };
        let (asks, asked) = mpsc::channel();
        let (ready, readied) = mpsc::channel();
        let (teller, process) = (tell.clone(), child.clone());
        thread::spawn(move || {
            // Ends without a message when the process went before it was ready, which the reader reports.
            if readied.recv().is_ok()
                && let Err(error) = converse(pid, &asked, &teller)
            {
                teller(News::Gone(format!("Its command socket failed: {error}")));
                let _ = lock(&process).kill();
            }
        });
        let reader = Reader {
            picture,
            view: view.clone(),
            heard: heard.clone(),
            ready,
        };
        let process = child.clone();
        thread::spawn(move || {
            let lost = reader.read(&socket, &tell).err();
            reader.picture.clear();
            if lost.is_some() {
                // It speaks, but not our language: there is no going on with it.
                let _ = lock(&process).kill();
            }
            tell(News::Gone(match (lost, wait(&process)) {
                (Some(error), _) => format!("It was stopped: {error}"),
                (None, Ok(status)) => ending(status),
                (None, Err(error)) => format!("It ended, and how is unknown: {error}"),
            }));
        });
        Ok(Self {
            view,
            asks,
            heard,
            child,
            next_seq: 1,
        })
    }

    /// The answer comes when the engine gives it. The receiver is cancelled if the engine goes first.
    pub fn ask(&self, command: Command, gesture: Option<u64>) -> oneshot::Receiver<Answer> {
        let (answer, wait) = oneshot::channel();
        // Fails when the process has just ended, which cancels the receiver.
        let _ = self.asks.send((command, gesture, answer));
        wait
    }

    pub fn input(&mut self, input: Input) {
        let seq = self.next_seq;
        self.next_seq += 1;
        // Fails when the process has just ended, which the reader reports.
        let _ = self.view.send(ToEngine::Input { seq, input });
    }

    /// How long ago the view last said anything.
    pub fn silence(&self) -> Duration {
        lock(&self.heard).elapsed()
    }

    /// For an engine that no longer listens.
    pub fn kill(self) {
        // Fails when it is gone already, which is what was wanted.
        let _ = lock(&self.child).kill();
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.view.send(ToEngine::Quit);
    }
}

fn ending(status: ExitStatus) -> String {
    match (status.code(), status.signal()) {
        (Some(0), _) => "It quit.".into(),
        (Some(code), _) => format!("It ended with exit code {code}."),
        (None, Some(signal)) => format!("It was ended by signal {signal}."),
        (None, None) => format!("It ended: {status}."),
    }
}

/// How the process ended, once it has closed the view. One that then hangs is killed. The lock is never held while
/// waiting, so `Engine::kill` never waits either.
fn wait(process: &Mutex<Child>) -> io::Result<ExitStatus> {
    let closed = Instant::now();
    loop {
        {
            let mut child = lock(process);
            if let Some(status) = child.try_wait()? {
                return Ok(status);
            }
            if closed.elapsed() > EXIT_GRACE {
                child.kill()?;
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Asks the engine what the editor asks, one at a time and in order, until either is gone.
fn converse(
    pid: u32,
    asked: &Receiver<Ask>,
    tell: &(impl Fn(News) + Clone + Send + 'static),
) -> io::Result<()> {
    let (client, events) = Client::connect(&engine_socket(pid)?)?;
    let teller = tell.clone();
    thread::spawn(move || {
        for event in events {
            teller(News::Event(event));
        }
    });
    tell(News::Ready);
    for (command, gesture, answer) in asked {
        let answered = match gesture {
            Some(gesture) => client.call_in_gesture(command, gesture),
            None => client.call(command),
        };
        // Nobody waits when the interface has moved on.
        let _ = answer.send(answered);
    }
    Ok(())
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
    view: Sender<ToEngine>,
    ring: u32,
    slot: usize,
}

impl Drop for Lease {
    fn drop(&mut self) {
        let _ = self.view.send(ToEngine::Release {
            ring: self.ring,
            slot: self.slot,
        });
    }
}

/// Reads the view on a thread of its own.
struct Reader {
    picture: LiveImage,
    view: Sender<ToEngine>,
    heard: Arc<Mutex<Instant>>,
    ready: Sender<()>,
}

impl Reader {
    /// Until the engine closes the socket. An error is a message that makes no sense.
    fn read(&self, socket: &Socket, tell: &impl Fn(News)) -> io::Result<()> {
        let mut current: Option<Ring> = None;
        let (mut frames, mut since) = (0, Instant::now());
        while let Some((message, fds)) = socket.receive()? {
            *lock(&self.heard) = Instant::now();
            match message {
                ToEditor::Ready => {
                    let _ = self.ready.send(());
                }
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
                ToEditor::Frame { ring, slot, .. } => {
                    let Some(ring) = current.as_ref().filter(|current| current.id == ring) else {
                        continue;
                    };
                    self.show(ring, slot)?;
                    frames += 1;
                    let elapsed = since.elapsed();
                    if elapsed >= Duration::from_secs(1) {
                        tell(News::Rate(frames as f32 / elapsed.as_secs_f32()));
                        (frames, since) = (0, Instant::now());
                    }
                }
            }
        }
        Ok(())
    }

    fn show(&self, ring: &Ring, slot: usize) -> io::Result<()> {
        let (fd, layout) = (ring.buffers.get(slot))
            .ok_or_else(|| io::Error::other("a frame in no buffer of the ring"))?;
        let (width, height) = ring.size;
        let extent = size(DevicePixels(width as i32), DevicePixels(height as i32));
        let lease = Lease {
            view: self.view.clone(),
            ring: ring.id,
            slot,
        };
        let frame = match ring.modifier {
            PLAIN_MEMORY => {
                let mut rows = vec![0; layout.stride as usize * height as usize];
                File::from(fd.try_clone()?).read_exact_at(&mut rows, layout.offset.into())?;
                // The lease ends here: the rows are ours.
                LiveImageFrame::bgra8(extent, layout.stride, rows).map_err(io::Error::other)?
            }
            modifier => {
                let plane = LiveImageDmabufPlane {
                    fd: fd.try_clone()?,
                    offset: layout.offset,
                    stride: layout.stride,
                };
                let dmabuf = LiveImageDmabuf::new(extent, ring.fourcc, modifier, vec![plane]);
                LiveImageFrame::from_dmabuf(dmabuf, Box::new(lease))
            }
        };
        self.picture.show(frame);
        Ok(())
    }
}
