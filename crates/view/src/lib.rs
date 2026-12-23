//! The view: frames from the engine to the editor that started it, and the pointer and the keys back. Typed messages over
//! a unix socket that keeps message bounds, with dmabufs beside them (SCM_RIGHTS). The engine gets its end as stdin.
//! Only what a window gives and takes: whatever an agent should be able to do too is a `locus_protocol::Command`.

use std::{
    io::{self, IoSlice, IoSliceMut},
    mem::MaybeUninit,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
};

use rustix::{
    cmsg_space,
    io::Errno,
    net::{
        AddressFamily, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer,
        SendAncillaryMessage, SendFlags, SocketFlags, SocketType, recvmsg, sendmsg, socketpair,
    },
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// Buffers in a ring: one shown, one waiting to be shown, one being drawn, and one to spare, as the engine's clock and
/// the screen's are not in step. With three, a fifth of the frames found no free buffer (spikes/viewport/README.md).
pub const RING: usize = 4;
/// The environment variable that names the editor's GPU to the engine, as frames can't be shared between two. Bevy's
/// renderer picks its GPU by it.
pub const GPU: &str = "WGPU_ADAPTER_NAME";
/// Longer than any message.
const MAX_BYTES: usize = 4096;

#[derive(Debug, Serialize, Deserialize)]
pub enum ToEngine {
    /// `seq` grows by one; the frame that first shows the input's effect names it.
    Input {
        seq: u64,
        input: Input,
    },
    /// Nothing reads the buffer any more.
    Release {
        ring: u32,
        slot: usize,
    },
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Button {
    Left,
    Middle,
    Right,
}

/// Positions and sizes are in the viewport's device pixels. While a button is held the pointer may be outside of it.
#[derive(Debug, Serialize, Deserialize)]
pub enum Input {
    Resize {
        width: u32,
        height: u32,
    },
    PointerMove {
        x: f32,
        y: f32,
    },
    PointerButton {
        button: Button,
        x: f32,
        y: f32,
        pressed: bool,
    },
    Wheel {
        lines: f32,
    },
    /// Without the repeats. The editor lets go of every key when the view loses the focus.
    Key {
        /// Where the key is: a name of Bevy's `KeyCode`.
        code: String,
        /// What it means: a name of Bevy's `Key`, or the text it types.
        key: String,
        pressed: bool,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub enum ToEditor {
    /// The engine takes commands on its socket now (`locus_protocol::engine_socket`).
    Ready,
    /// Twice a second from a thread that does nothing else, so its absence means that the process stands still. `progress`
    /// grows with every frame and tick begun: what does not grow it may be long work or an endless loop.
    Beat { progress: u64 },
    /// The engine can't go on and ends. Why, for a person.
    Failed { why: String },
    /// New buffers, one descriptor each beside the message. Frames of an older ring are to be dropped.
    Ring {
        ring: u32,
        width: u32,
        height: u32,
        fourcc: u32,
        modifier: u64,
        layouts: Vec<Layout>,
    },
    /// The GPU has finished this buffer. The engine leaves it alone until `Release`.
    Frame {
        ring: u32,
        slot: usize,
        /// The newest input it reflects.
        input_seq: u64,
        /// From the frame's last submit until the GPU was done with it.
        finish_us: u64,
    },
}

/// Where a buffer's one plane lies in its dmabuf.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Layout {
    pub offset: u32,
    pub stride: u32,
}

/// One end of the connection. Any thread may send.
pub struct Socket(OwnedFd);

impl Socket {
    pub fn pair() -> io::Result<(Self, OwnedFd)> {
        let (ours, theirs) = socketpair(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::CLOEXEC,
            None,
        )?;
        Ok((Self(ours), theirs))
    }

    /// The end the parent process gave us as stdin.
    pub fn from_stdin() -> io::Result<Self> {
        Ok(Self(io::stdin().as_fd().try_clone_to_owned()?))
    }

    pub fn send(&self, message: &impl Serialize, fds: &[BorrowedFd<'_>]) -> io::Result<()> {
        let bytes = serde_json::to_vec(message)?;
        let mut space = [MaybeUninit::uninit(); cmsg_space!(ScmRights(RING))];
        let mut control = SendAncillaryBuffer::new(&mut space);
        if !fds.is_empty() && !control.push(SendAncillaryMessage::ScmRights(fds)) {
            return Err(io::Error::other("more descriptors than a ring has"));
        }
        sendmsg(
            &self.0,
            &[IoSlice::new(&bytes)],
            &mut control,
            SendFlags::NOSIGNAL,
        )?;
        Ok(())
    }

    /// The next message and its descriptors; `None` once the other end is gone.
    pub fn receive<T: DeserializeOwned>(&self) -> io::Result<Option<(T, Vec<OwnedFd>)>> {
        let mut bytes = [0; MAX_BYTES];
        let mut space = [MaybeUninit::uninit(); cmsg_space!(ScmRights(RING))];
        let mut control = RecvAncillaryBuffer::new(&mut space);
        let received = loop {
            let mut parts = [IoSliceMut::new(&mut bytes)];
            match recvmsg(&self.0, &mut parts, &mut control, RecvFlags::CMSG_CLOEXEC) {
                Err(Errno::INTR) => {}
                // It died with messages of ours unread.
                Err(Errno::CONNRESET) => return Ok(None),
                other => break other?.bytes,
            }
        };
        if received == 0 {
            return Ok(None);
        }
        let fds = control
            .drain()
            .filter_map(|message| match message {
                RecvAncillaryMessage::ScmRights(fds) => Some(fds),
                _ => None,
            })
            .flatten()
            .collect();
        Ok(Some((serde_json::from_slice(&bytes[..received])?, fds)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs::File,
        io::{Read, Write},
    };

    #[test]
    fn a_message_brings_its_descriptors_and_a_closed_end_is_none() {
        let (ours, theirs) = Socket::pair().unwrap();
        let theirs = Socket(theirs);
        let (mut reader, writer) = io::pipe().unwrap();
        ours.send(&ToEngine::Quit, &[writer.as_fd()]).unwrap();
        ours.send(&ToEngine::Release { ring: 1, slot: 2 }, &[])
            .unwrap();
        drop((ours, writer));

        let (message, mut fds) = theirs.receive::<ToEngine>().unwrap().unwrap();
        assert!(matches!(message, ToEngine::Quit));
        let mut passed = File::from(fds.remove(0));
        passed.write_all(b"through").unwrap();
        drop(passed);
        let mut text = String::new();
        reader.read_to_string(&mut text).unwrap();
        assert_eq!(text, "through");

        let (message, fds) = theirs.receive::<ToEngine>().unwrap().unwrap();
        assert!(matches!(message, ToEngine::Release { ring: 1, slot: 2 }));
        assert!(fds.is_empty());
        assert!(theirs.receive::<ToEngine>().unwrap().is_none());
    }
}
