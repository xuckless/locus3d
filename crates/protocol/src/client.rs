//! The client side of a connection, for the editor and the MCP server. Any thread may call.

use std::collections::HashMap;
use std::io::{self, BufReader};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use crate::{
    Command, CommandError, Event, FromEngine, Reply, Request, read_message, write_message,
};

type Answer = Result<Reply, CommandError>;

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error(transparent)]
    Refused(#[from] CommandError),
    #[error("the engine is gone")]
    Gone,
    #[error("the engine did not answer in {0:?}; what was asked may still happen")]
    Slow(Duration),
}

/// Who waits for which answer.
enum Line {
    Open {
        next: u64,
        waiting: HashMap<u64, Sender<Answer>>,
    },
    Closed,
}

pub struct Client {
    stream: UnixStream,
    line: Arc<Mutex<Line>>,
}

impl Client {
    /// Connects to an engine's socket. The receiver gets its news and ends with the connection.
    pub fn connect(socket: &Path) -> io::Result<(Self, Receiver<Event>)> {
        let stream = UnixStream::connect(socket)?;
        let mut incoming = BufReader::new(stream.try_clone()?);
        let line = Arc::new(Mutex::new(Line::Open {
            next: 0,
            waiting: HashMap::new(),
        }));
        let (news, events) = channel();
        let shared = line.clone();
        thread::spawn(move || {
            // A message we can't read ends the connection like a closed socket: nothing after it can be trusted.
            while let Ok(Some(message)) = read_message(&mut incoming) {
                match message {
                    FromEngine::News(event) => {
                        // A client may not care for news.
                        let _ = news.send(event);
                    }
                    FromEngine::Answer { number, result } => {
                        let mut line = shared.lock().unwrap_or_else(PoisonError::into_inner);
                        if let Line::Open { waiting, .. } = &mut *line
                            && let Some(caller) = waiting.remove(&number)
                        {
                            let _ = caller.send(result);
                        }
                    }
                }
            }
            // Drops every waiting sender, which wakes its caller with `Gone`.
            *shared.lock().unwrap_or_else(PoisonError::into_inner) = Line::Closed;
        });
        Ok((Self { stream, line }, events))
    }

    /// Asks and waits for the answer.
    pub fn call(&self, command: Command) -> Result<Reply, ClientError> {
        self.ask(command, None, Duration::MAX)
    }

    /// Like `call`, giving up after `limit`: for callers that must not hang on a frozen engine.
    pub fn call_within(&self, command: Command, limit: Duration) -> Result<Reply, ClientError> {
        self.ask(command, None, limit)
    }

    /// Like `call`, for one of several edits that are to be undone together ([`Request::gesture`]).
    pub fn call_in_gesture(&self, command: Command, gesture: u64) -> Result<Reply, ClientError> {
        self.ask(command, Some(gesture), Duration::MAX)
    }

    fn ask(
        &self,
        command: Command,
        gesture: Option<u64>,
        limit: Duration,
    ) -> Result<Reply, ClientError> {
        let (answer, wait) = channel();
        let number = {
            let mut line = self.line.lock().unwrap_or_else(PoisonError::into_inner);
            let Line::Open { next, waiting } = &mut *line else {
                return Err(ClientError::Gone);
            };
            let number = *next;
            *next += 1;
            waiting.insert(number, answer);
            // Written under the lock, so two callers' lines never mix.
            if write_message(
                &mut &self.stream,
                &Request {
                    number,
                    command,
                    gesture,
                },
            )
            .is_err()
            {
                *line = Line::Closed;
                return Err(ClientError::Gone);
            }
            number
        };
        match wait.recv_timeout(limit) {
            Ok(answer) => Ok(answer?),
            Err(RecvTimeoutError::Disconnected) => Err(ClientError::Gone),
            Err(RecvTimeoutError::Timeout) => {
                let mut line = self.line.lock().unwrap_or_else(PoisonError::into_inner);
                if let Line::Open { waiting, .. } = &mut *line {
                    waiting.remove(&number);
                }
                Err(ClientError::Slow(limit))
            }
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // Ends the reading thread, which holds a copy of the stream.
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}
