//! The process that has the language model, and what the engine and it say to each other: a line of JSON each, over its
//! standard input and output. It is the engine's own program, started with `ARGUMENT` in the project's directory. A model
//! that crashes or is slow takes nothing else with it. It ends with the engine, whose end closes its input.
//!
//! To add a model, add a variant to `ModelFile` and a `Model` for it.

use std::collections::BTreeSet;
use std::fs;
use std::io::{BufReader, stdin, stdout};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use locus_protocol::{read_message, write_message};
use serde::{Deserialize, Serialize};

use super::llama::{self, Setting};

/// Has the engine's program be this process.
pub const ARGUMENT: &str = "--mind";
/// The project's file that says which model there is.
pub const FILE: &str = "mind.json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub by: String,
    pub text: String,
}

/// All that a model is told.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Question {
    /// The name in the lines of whom it speaks for.
    pub me: String,
    /// Who that is.
    pub about: String,
    /// What was said before, the oldest first.
    pub lines: Vec<Line>,
    pub by: String,
    pub text: String,
    /// Not empty: it answers with one of these.
    pub choices: Vec<String>,
    /// It gets a picture of what is before its eyes.
    pub sees: bool,
    /// About so many at most.
    pub words: u32,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToWorker {
    Answer {
        number: u64,
        question: Question,
        picture: Option<PathBuf>,
    },
    /// Nobody waits for this one any more.
    Stop(u64),
}

/// What comes of a question, in this order: any number of parts, then one of the others.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Heard {
    Said(String),
    Done,
    Failed(String),
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FromWorker {
    pub number: u64,
    pub heard: Heard,
}

/// What `mind.json` holds.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelFile {
    /// No model: the answers are in a file of the project.
    StandIn(String),
    /// A GGUF file, run by llama.cpp.
    Llama(Setting),
}

impl ModelFile {
    /// None without the file: then there is no model, and that is no fault.
    pub fn read(project: &Path) -> Result<Option<Self>, String> {
        let file = project.join(FILE);
        if !file.exists() {
            return Ok(None);
        }
        parse(&file).map(Some)
    }

    /// As `questions` tells it.
    pub fn title(&self) -> String {
        match self {
            Self::StandIn(file) => format!("no model, but the answers in {file}"),
            Self::Llama(setting) => setting.model.display().to_string(),
        }
    }

    fn open(self, project: &Path) -> Result<Box<dyn Model>, String> {
        match self {
            Self::StandIn(file) => Ok(Box::new(StandIn(project.join(file)))),
            Self::Llama(setting) => Ok(Box::new(setting.open(project)?)),
        }
    }
}

fn parse<T: for<'a> Deserialize<'a>>(file: &Path) -> Result<T, String> {
    let failed = |error: String| format!("{}: {error}", file.display());
    let text = fs::read_to_string(file).map_err(|error| failed(error.to_string()))?;
    serde_json::from_str(&text).map_err(|error| failed(error.to_string()))
}

pub trait Model {
    /// Hands over the answer in parts as they come. `say` is false once nobody listens any more.
    fn answer(
        &self,
        question: &Question,
        picture: Option<&Path>,
        say: &mut dyn FnMut(&str) -> bool,
    ) -> Result<(), String>;
}

/// Gives answers that somebody wrote down, for tests and for work without a model. The file is read for each question.
struct StandIn(PathBuf);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Script {
    /// Seconds before each word.
    #[serde(default)]
    pause: f32,
    /// The first that fits is taken.
    answers: Vec<Written>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    /// It is for questions with this in their text; "" is in all.
    #[serde(default)]
    to: String,
    /// It is only for those in whose name this is said.
    #[serde(default)]
    about: String,
    #[serde(flatten)]
    does: Does,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Does {
    /// "{picture}" in it becomes the size of the picture, such as "512 by 288".
    Say(String),
    Fail(String),
    /// The process ends with this code, as in a crash.
    End(i32),
}

impl Model for StandIn {
    fn answer(
        &self,
        question: &Question,
        picture: Option<&Path>,
        say: &mut dyn FnMut(&str) -> bool,
    ) -> Result<(), String> {
        let has = |whole: &str, part: &str| whole.to_lowercase().contains(&part.to_lowercase());
        let Script { pause, answers } = parse(&self.0)?;
        let mut answers = answers.iter();
        let fits =
            |one: &&Written| has(&question.text, &one.to) && has(&question.about, &one.about);
        let written = answers.find(fits);
        let written = written.ok_or("the stand-in has no answer to this")?;
        let text = match &written.does {
            Does::Say(text) => text,
            Does::Fail(why) => return Err(why.clone()),
            Does::End(code) => leave(*code),
        };
        let picture = picture.map(image::image_dimensions).transpose();
        let picture = picture.map_err(|error| error.to_string())?;
        let size = picture.map(|(width, height)| format!("{width} by {height}"));
        let text = text.replace("{picture}", size.as_deref().unwrap_or("no picture"));
        for word in text.split_inclusive(' ') {
            thread::sleep(Duration::from_secs_f32(pause));
            if !say(word) {
                break;
            }
        }
        Ok(())
    }
}

/// Answers questions, one after the other, until the engine is gone.
pub fn run() -> ! {
    let (orders, asked) = channel();
    let stopped = Arc::new(Mutex::new(BTreeSet::new()));
    let stops = stopped.clone();
    thread::spawn(move || {
        let mut from = BufReader::new(stdin().lock());
        while let Ok(Some(order)) = read_message(&mut from) {
            match order {
                ToWorker::Answer {
                    number,
                    question,
                    picture,
                } => drop(orders.send((number, question, picture))),
                ToWorker::Stop(number) => {
                    stops.lock().expect("nobody panics with it").insert(number);
                }
            }
        }
        // Whatever the model is in the middle of.
        leave(0);
    });
    let project = Path::new(".");
    let model = ModelFile::read(project)
        .and_then(|file| file.ok_or(format!("{FILE} is gone")))
        .and_then(|file| file.open(project));
    for (number, question, picture) in asked {
        let tell = |heard: Heard| {
            // Without the engine it ends by its input.
            let _ = write_message(&mut stdout().lock(), &FromWorker { number, heard });
        };
        let listens = || !(stopped.lock().expect("nobody panics with it")).contains(&number);
        if !listens() {
            continue;
        }
        let mut say = |part: &str| {
            tell(Heard::Said(part.into()));
            listens()
        };
        let answered = (model.as_ref().map_err(String::clone))
            .and_then(|model| model.answer(&question, picture.as_deref(), &mut say));
        tell(match answered {
            Ok(()) => Heard::Done,
            Err(why) => Heard::Failed(why),
        });
    }
    leave(0)
}

fn leave(code: i32) -> ! {
    llama::end();
    process::exit(code)
}
