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
use locus_view::{GPU, Input, Layout, Socket, ToEditor, ToEngine};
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

/// The engine keeps the later commands of one client waiting behind a slow one, so what is slow goes as another client's.
const LANES: usize = 3;

fn lane(command: &Command) -> usize {
    match command {
        // Answered when the scripts are built, which can take minutes.
        Command::Scripts {} | Command::Replay { .. } => 1,
        // Drawn one after the other, some seconds each.
        Command::Preview { .. } => 2,
        _ => 0,
    }
}

/// DRM's "no modifier known". A ring that says so is plain memory with BGRA rows, not a dmabuf: the stand-in engine
/// (examples/stand-in.rs) has no GPU to share from.
const PLAIN_MEMORY: u64 = 0x00ff_ffff_ffff_ffff;

/// How long the process may take to exit once it has closed the view.
const EXIT_GRACE: Duration = Duration::from_secs(2);

/// When the engine last gave each sign of life.
#[derive(Clone, Copy)]
pub struct Pulse {
    /// Anything at all.
    pub heard: Instant,
    /// A frame or a tick begun.
    pub moved: Instant,
    pub drew: Instant,
    /// The last count of frames and ticks (`ToEditor::Beat`).
    progress: u64,
}

impl Pulse {
    fn feel(&mut self, message: &ToEditor) {
        let now = Instant::now();
        self.heard = now;
        match message {
            ToEditor::Frame { .. } => (self.moved, self.drew) = (now, now),
            ToEditor::Beat { progress } if *progress != self.progress => {
                (self.moved, self.progress) = (now, *progress);
            }
            _ => {}
        }
    }
}

/// Threads here share only plain values, which a panic in one can't leave half made.
fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A running engine. Dropping it asks the process to quit; it also quits by itself when the view closes.
pub struct Engine {
    view: Sender<ToEngine>,
    asks: [Sender<Ask>; LANES],
    pulse: Arc<Mutex<Pulse>>,
    child: Arc<Mutex<Child>>,
    next_seq: u64,
}

impl Engine {
    /// Starts `binary` in `project` on `scene`, on the GPU of this name. Its frames show in `picture`; each news carries
    /// `run`, so those of an earlier process can be told apart.
    pub fn start(
        binary: &Path,
        project: &Path,
        scene: Option<&Path>,
        gpu: Option<&str>,
        picture: LiveImage,
        run: u32,
        news: UnboundedSender<(u32, News)>,
    ) -> io::Result<Self> {
        let (socket, theirs) = Socket::pair()?;
        let child = std::process::Command::new(binary)
            .arg("--view")
            .args(scene.map(AsRef::<OsStr>::as_ref))
            .current_dir(project)
            .envs(gpu.map(|gpu| (GPU, gpu)))
            .stdin(Stdio::from(theirs))
            .spawn()?;
        let pid = child.id();
        let socket = Arc::new(socket);
        let child = Arc::new(Mutex::new(child));
        let now = Instant::now();
        let pulse = Arc::new(Mutex::new(Pulse {
            heard: now,
            moved: now,
            drew: now,
            progress: 0,
        }));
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
        let (asks, asked): (Vec<_>, Vec<_>) = (0..LANES).map(|_| mpsc::channel()).unzip();
        let asks = asks.try_into().expect("as many as there are lanes");
        let (ready, readied) = mpsc::channel();
        let (teller, process) = (tell.clone(), child.clone());
        thread::spawn(move || {
            // Ends without a message when the process went before it was ready, which the reader reports.
            if readied.recv().is_ok()
                && let Err(error) = converse(pid, asked, &teller)
            {
                teller(News::Gone(format!("Its command socket failed: {error}")));
                let _ = lock(&process).kill();
            }
        });
        let reader = Reader {
            picture,
            view: view.clone(),
            pulse: pulse.clone(),
            ready,
        };
        let process = child.clone();
        thread::spawn(move || {
            let ended = reader.read(&socket, &tell);
            reader.picture.clear();
            if ended.is_err() {
                // It speaks, but not our language: there is no going on with it.
                let _ = lock(&process).kill();
            }
            tell(News::Gone(match (ended, wait(&process)) {
                (Err(error), _) => format!("It was stopped: {error}"),
                (Ok(Some(why)), _) => why,
                (Ok(None), Ok(status)) => ending(status),
                (Ok(None), Err(error)) => format!("It ended, and how is unknown: {error}"),
            }));
        });
        Ok(Self {
            view,
            asks,
            pulse,
            child,
            next_seq: 1,
        })
    }

    /// The answer comes when the engine gives it. The receiver is cancelled if the engine goes first.
    pub fn ask(&self, command: Command, gesture: Option<u64>) -> oneshot::Receiver<Answer> {
        let (answer, wait) = oneshot::channel();
        // Fails when the process has just ended, which cancels the receiver.
        let _ = self.asks[lane(&command)].send((command, gesture, answer));
        wait
    }

    pub fn input(&mut self, input: Input) {
        let seq = self.next_seq;
        self.next_seq += 1;
        // Fails when the process has just ended, which the reader reports.
        let _ = self.view.send(ToEngine::Input { seq, input });
    }

    pub fn pulse(&self) -> Pulse {
        *lock(&self.pulse)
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

/// Speaks with the engine until it or the editor is gone.
fn converse(
    pid: u32,
    asked: Vec<Receiver<Ask>>,
    tell: &(impl Fn(News) + Clone + Send + 'static),
) -> io::Result<()> {
    let socket = engine_socket(pid)?;
    let (client, events) = Client::connect(&socket)?;
    let mut lanes = asked.into_iter();
    let first = lanes.next().expect("there is one");
    for asked in lanes {
        // The same news again: nobody listens.
        let (client, _) = Client::connect(&socket)?;
        thread::spawn(move || pass_on(&client, asked));
    }
    let teller = tell.clone();
    thread::spawn(move || {
        for event in events {
            teller(News::Event(event));
        }
    });
    tell(News::Ready);
    pass_on(&client, first);
    Ok(())
}

/// Asks what the editor asks, one at a time and in order.
fn pass_on(client: &Client, asked: Receiver<Ask>) {
    for (command, gesture, answer) in asked {
        let answered = match gesture {
            Some(gesture) => client.call_in_gesture(command, gesture),
            None => client.call(command),
        };
        // Nobody waits when the interface has moved on.
        let _ = answer.send(answered);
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
    pulse: Arc<Mutex<Pulse>>,
    ready: Sender<()>,
}

impl Reader {
    /// Until the engine closes the socket; gives the reason, if the engine named one. An error is a message that makes no
    /// sense.
    fn read(&self, socket: &Socket, tell: &impl Fn(News)) -> io::Result<Option<String>> {
        let mut current: Option<Ring> = None;
        let mut reason = None;
        let (mut frames, mut since) = (0, Instant::now());
        while let Some((message, fds)) = socket.receive()? {
            lock(&self.pulse).feel(&message);
            match message {
                ToEditor::Beat { .. } => {}
                ToEditor::Failed { why } => reason = Some(why),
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
        Ok(reason)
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
