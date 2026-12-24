//! The answers of a model in a file, with the ticks they came after, so that a playtest repeats without the model. A line
//! is added as something happens: also of a game that ends in a crash it has all.

use std::collections::{BTreeMap, VecDeque};
use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;

use locus_protocol::{read_message, write_message};
use serde::{Deserialize, Serialize};

use super::worker::{Heard, Question};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Entry {
    Asked {
        number: u64,
        question: Question,
    },
    Heard {
        number: u64,
        /// After the question.
        ticks: u64,
        heard: Heard,
    },
}

/// What came of a question, each with the ticks after it.
pub type Course = VecDeque<(u64, Heard)>;

/// One that is written.
pub struct Recorder(File);

impl Recorder {
    /// Begins the file anew.
    pub fn new(path: &Path) -> Result<Self, String> {
        let made =
            (path.parent().map_or(Ok(()), fs::create_dir_all)).and_then(|()| File::create(path));
        made.map(Self)
            .map_err(|error| told(path, &error.to_string()))
    }

    pub fn asked(&mut self, number: u64, question: &Question) -> Result<(), String> {
        let question = question.clone();
        self.write(&Entry::Asked { number, question })
    }

    pub fn heard(&mut self, number: u64, ticks: u64, heard: &Heard) -> Result<(), String> {
        let heard = heard.clone();
        self.write(&Entry::Heard {
            number,
            ticks,
            heard,
        })
    }

    fn write(&mut self, entry: &Entry) -> Result<(), String> {
        write_message(&mut self.0, entry).map_err(|error| error.to_string())
    }
}

/// One that is played: each question once, in the order they were asked.
#[derive(Default)]
pub struct Tape(Vec<(Question, Course)>);

impl Tape {
    pub fn read(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|error| told(path, &error.to_string()))?;
        let mut from = BufReader::new(file);
        let mut all: BTreeMap<u64, (Question, Course)> = BTreeMap::new();
        let mut line = 1;
        let wrong = |line: u32, why: &str| Err(told(path, &format!("line {line}: {why}")));
        loop {
            match read_message(&mut from) {
                Ok(None) => return Ok(Self(all.into_values().collect())),
                Ok(Some(Entry::Asked { number, question })) => {
                    all.insert(number, (question, Course::new()));
                }
                Ok(Some(Entry::Heard {
                    number,
                    ticks,
                    heard,
                })) => match all.get_mut(&number) {
                    Some((_, course)) => course.push_back((ticks, heard)),
                    None => return wrong(line, "an answer to what was not asked"),
                },
                Err(error) => return wrong(line, &error.to_string()),
            }
            line += 1;
        }
    }

    /// What came of this question, the next time it was asked.
    pub fn take(&mut self, question: &Question) -> Option<Course> {
        let at = self.0.iter().position(|(asked, _)| asked == question)?;
        Some(self.0.remove(at).1)
    }
}

fn told(path: &Path, error: &str) -> String {
    format!("{}: {error}", path.display())
}
