//! Those that a language model speaks and chooses for. The model is in a process of its own (`worker`), and no tick waits for
//! it: what has come by then is heard at the beginning of a tick, the rest in a later one. What was heard when can be
//! recorded and played (`tape`); then a game repeats to the tick, without a model.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};
use std::{fs, io, thread};

use bevy::prelude::*;
use locus_protocol::{
    Answers, Ask, CommandError, Id, Level, Open, Questions, read_message, write_message,
};
use serde_json::json;

use crate::ids::{Ids, SceneId};
use crate::look::Sight;
use crate::mode::Game;
use crate::picture::Picture;
use crate::preview::Program;
use crate::script::{Project, inside};
use crate::senses::Senses;
use crate::{cameras, replay, server, signal, trust};
use tape::{Course, Recorder, Tape};
use worker::{FromWorker, Heard, Line, ModelFile, Question, ToWorker};

mod llama;
mod tape;
pub mod worker;

/// The engine's own signals. Their data is the text, the choice, and why there is no answer.
const ANSWERED: &str = "answered";
const CHOSE: &str = "chose";
const SPEECHLESS: &str = "speechless";
/// What the model sees, in pixels.
const PICTURE: Vec2 = vec2(512.0, 288.0);
/// A model that says nothing for so long is given up. It may have to load first.
const PATIENCE: Duration = Duration::from_secs(120);

/// Has a language model speak and choose for the entity, if the project has one: scripts, behaviours and commands `ask` it,
/// and `Dialogue` has what it says.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Dialogue)]
pub struct Persona {
    /// Who it is, how it speaks, and what it knows and wants, in words for the model.
    pub about: String,
    /// So many lines of the `Dialogue` are kept.
    pub remembers: u32,
}

impl Default for Persona {
    fn default() -> Self {
        Self {
            about: String::new(),
            remembers: 12,
        }
    }
}

/// What was said to and by a `Persona`. The engine writes it, the last line word by word as it is spoken. Scripts may add
/// lines, for what it has heard.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Dialogue {
    pub state: DialogueState,
    /// The oldest first.
    pub lines: Vec<DialogueLine>,
    /// What it chose last.
    pub choice: String,
    /// Why it is `Speechless`.
    pub why: String,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum DialogueState {
    #[default]
    Silent,
    /// It was asked, and nothing has come yet.
    Thinking,
    Speaking,
    /// There is no answer to the last question.
    Speechless,
}

#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct DialogueLine {
    pub by: String,
    pub text: String,
}

pub fn check_persona(persona: &mut Persona) -> Result<(), String> {
    match persona.remembers > 0 {
        true => Ok(()),
        false => Err("a Persona remembers 1 line or more".into()),
    }
}

/// Where the answer to a question is.
enum Stage {
    /// Its picture is being taken.
    Looking(Box<Picture>, PathBuf),
    /// The worker has it, and the picture is there.
    Asked(Option<PathBuf>),
    /// All has come, and waits in `arrived` for the next tick. Or it comes from the replay that is played.
    Come,
    Played(Course),
}

struct Pending {
    id: Id,
    question: Question,
    /// The tick in which it was asked.
    since: u64,
    /// As much of the answer as was heard.
    text: String,
    stage: Stage,
    /// When something came last.
    last: Instant,
}

/// How answers are kept in this game.
#[derive(Default)]
enum Reel {
    #[default]
    None,
    Recording(Recorder),
    Playing(Tape),
}

struct Worker {
    /// What it was started with.
    model: ModelFile,
    child: Child,
    /// None once it is to end.
    orders: Option<ChildStdin>,
    heard: Mutex<Receiver<FromWorker>>,
}

impl Worker {
    fn start(program: &Path, project: &Path, model: ModelFile) -> io::Result<Self> {
        let mut child = Command::new(program)
            .arg(worker::ARGUMENT)
            .current_dir(project)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let orders = child.stdin.take();
        let mut from = io::BufReader::new(child.stdout.take().expect("it is piped"));
        let (tell, heard) = channel();
        thread::spawn(move || {
            while let Ok(Some(message)) = read_message(&mut from) {
                if tell.send(message).is_err() {
                    return;
                }
            }
        });
        let heard = Mutex::new(heard);
        Ok(Self {
            model,
            child,
            orders,
            heard,
        })
    }
}

impl Worker {
    fn tell(&mut self, order: &ToWorker) -> io::Result<()> {
        write_message(self.orders.as_mut().expect("it is not to end yet"), order)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        /// To end what it has started itself.
        const TIME: Duration = Duration::from_secs(2);
        self.orders = None;
        let since = Instant::now();
        while matches!(self.child.try_wait(), Ok(None)) && since.elapsed() < TIME {
            thread::sleep(Duration::from_millis(5));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Resource, Default)]
struct Minds {
    from: Answers,
    reel: Reel,
    /// Started when the first question of all is asked.
    worker: Option<Worker>,
    /// Never used twice, as an answer to an old question may still be under way.
    next: u64,
    pending: BTreeMap<u64, Pending>,
    /// What the next tick hears, in the order it came.
    arrived: Vec<(u64, Heard)>,
    /// What came of those that are over: the answer, or why there is none.
    over: BTreeMap<u64, Result<String, String>>,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Minds>().add_systems(Update, collect);
}

/// A game begins, with a tape at its beginning.
pub fn begin(world: &mut World) {
    end(world);
    // It has the answers itself, and a recording of the project stays as it is.
    if replay::is_played(world) {
        return;
    }
    let project = world.resource::<Project>().0.clone();
    let mut minds = world.resource_mut::<Minds>();
    let reel = match &minds.from {
        Answers::Model => Ok(Reel::None),
        Answers::Record(file) => Recorder::new(&project.join(file)).map(Reel::Recording),
        Answers::Recorded(file) => Tape::read(&project.join(file)).map(Reel::Playing),
    };
    match reel {
        Ok(reel) => minds.reel = reel,
        Err(error) => server::say(world, Level::Error, "minds", error),
    }
}

/// The game is over, and nobody waits for an answer any more.
pub fn end(world: &mut World) {
    stop_all(world);
    world.resource_mut::<Minds>().reel = Reel::None;
}

fn stop_all(world: &mut World) {
    let mut minds = world.resource_mut::<Minds>();
    let left: Vec<u64> = minds.pending.keys().copied().collect();
    minds.over.clear();
    for number in left {
        stop(world, number);
    }
}

/// The questions without a whole answer, for a game that is saved.
pub fn open(world: &World) -> BTreeMap<Id, Question> {
    let pending = world.resource::<Minds>().pending.values();
    pending.map(|one| (one.id, one.question.clone())).collect()
}

/// For a game that was loaded: those questions are asked again, as nothing else is known of their answers. What was
/// recorded or played of answers so far goes on.
pub fn ask_again(world: &mut World, questions: BTreeMap<Id, Question>) {
    stop_all(world);
    for (id, question) in questions {
        let Some(entity) = world.resource::<Ids>().get(id) else {
            continue;
        };
        let Some(mut dialogue) = world.get_mut::<Dialogue>(entity) else {
            continue;
        };
        // It begins its line anew.
        if dialogue.state == DialogueState::Speaking {
            dialogue.lines.pop();
        }
        dialogue.state = DialogueState::Thinking;
        put(world, id, entity, question);
    }
}

/// Where the answers come from in the games to come.
pub fn use_answers(world: &mut World, from: Answers) -> Result<(), CommandError> {
    if let Answers::Record(file) | Answers::Recorded(file) = &from
        && !inside(Path::new(file))
    {
        return Err(CommandError::BadValue(
            "answers are in a file inside the project, such as \"playtests/talk.answers.jsonl\""
                .into(),
        ));
    }
    if let Answers::Recorded(file) = &from {
        let file = world.resource::<Project>().0.join(file);
        Tape::read(&file).map_err(CommandError::File)?;
    }
    world.resource_mut::<Minds>().from = from;
    Ok(())
}

/// Asks the model for an entity, whose earlier question is given up. Gives the number of the question, for `outcome`.
pub fn ask(world: &mut World, id: Id, ask: Ask) -> Result<u64, CommandError> {
    let entity = world.resource::<Ids>().get(id);
    let entity = entity.ok_or(CommandError::NoEntity(id))?;
    let persona = world.get::<Persona>(entity).cloned();
    let persona = persona.ok_or(CommandError::NoComponent("Persona".into()))?;
    let name = world.get::<Name>(entity).map(Name::to_string);
    let name = name.unwrap_or_default();
    let twice = |at: usize| ask.choices[..at].contains(&ask.choices[at]);
    let wrong = [
        (ask.text.trim().is_empty(), "the question has no text"),
        (ask.words == 0, "an answer has 1 word or more"),
        (
            ask.choices.len() == 1,
            "one choice is none; give two or more",
        ),
        (
            (0..ask.choices.len()).any(twice),
            "two choices are the same",
        ),
        (
            ask.choices.iter().any(|choice| choice.trim().is_empty()),
            "a choice is empty",
        ),
    ];
    if let Some((_, why)) = wrong.iter().find(|(is_wrong, _)| *is_wrong) {
        return Err(CommandError::BadValue((*why).into()));
    }
    let earlier = numbers_of(world, id);
    earlier.into_iter().for_each(|number| stop(world, number));

    let mut dialogue = world
        .get_mut::<Dialogue>(entity)
        .expect("a Persona requires it");
    let lines = (dialogue.lines.iter()).map(|DialogueLine { by, text }| Line {
        by: by.clone(),
        text: text.clone(),
    });
    let question = Question {
        me: name,
        about: persona.about,
        lines: lines.collect(),
        by: ask.by,
        text: ask.text,
        choices: ask.choices,
        sees: ask.sees,
        words: ask.words,
    };
    dialogue.state = DialogueState::Thinking;
    dialogue.why.clear();
    // What it is to choose, or what nobody says, is nothing that it has heard.
    if question.choices.is_empty() && !question.by.is_empty() {
        dialogue.lines.push(DialogueLine {
            by: question.by.clone(),
            text: question.text.clone(),
        });
        keep(&mut dialogue.lines, persona.remembers);
    }
    Ok(put(world, id, entity, question))
}

/// Has a question answered, whose number it gives.
fn put(world: &mut World, id: Id, entity: Entity, question: Question) -> u64 {
    let now = world.resource::<Game>().tick();
    let mut minds = world.resource_mut::<Minds>();
    let number = minds.next;
    minds.next += 1;
    if let Reel::Recording(recorder) = &mut minds.reel
        && let Err(error) = recorder.asked(number, &question)
    {
        signal::tell(world, format!("the answers can't be recorded: {error}"));
    }
    let stage = begin_answer(world, entity, number, &question);
    let mut minds = world.resource_mut::<Minds>();
    let stage = stage.unwrap_or_else(|why| {
        // As one that comes from the model: it is heard in the next tick, and recorded.
        minds.arrived.push((number, Heard::Failed(why)));
        Stage::Come
    });
    let pending = Pending {
        id,
        question,
        since: now,
        text: String::new(),
        stage,
        last: Instant::now(),
    };
    minds.pending.insert(number, pending);
    number
}

fn begin_answer(
    world: &mut World,
    entity: Entity,
    number: u64,
    question: &Question,
) -> Result<Stage, String> {
    if replay::is_played(world) {
        return Ok(Stage::Come);
    }
    if let Reel::Playing(tape) = &mut world.resource_mut::<Minds>().reel {
        let course = tape.take(question);
        return course.map(Stage::Played).ok_or_else(|| {
            "the recording has no answer to this question; the game has changed since, so record it anew".into()
        });
    }
    let project = &world.resource::<Project>().0;
    // The program there is none that could be started again.
    if cfg!(target_os = "android") {
        return Err("there are no models on Android yet, only recorded answers".into());
    }
    let model = ModelFile::read(project)?;
    let model =
        model.ok_or_else(|| format!("the project has no model: there is no {}", worker::FILE))?;
    let mut minds = world.resource_mut::<Minds>();
    if minds
        .worker
        .as_ref()
        .is_some_and(|worker| worker.model != model)
    {
        // What it was asked is lost, and those who asked are told.
        minds.worker = None;
        collect(world);
    }
    let project = &world.resource::<Project>().0;
    if !question.sees {
        order(world, number, question.clone(), None)?;
        return Ok(Stage::Asked(None));
    }
    let directory = project.join(".locus/seen");
    fs::create_dir_all(&directory).map_err(|error| format!("{}: {error}", directory.display()))?;
    let path = directory.join(format!("{}-{number}.png", std::process::id()));
    let eyes = world
        .get::<Senses>(entity)
        .cloned()
        .unwrap_or_default()
        .eyes;
    let mut pose = cameras::place(world, entity).compute_transform();
    pose.translation = pose.transform_point(eyes);
    pose.scale = Vec3::ONE;
    let sight = Sight::of(pose, Projection::default(), PICTURE);
    let picture = Picture::of(world, path.clone(), sight).map_err(|error| error.to_string())?;
    Ok(Stage::Looking(Box::new(picture), path))
}

/// Hands a question to the worker, which is started if it is not there.
fn order(
    world: &mut World,
    number: u64,
    question: Question,
    picture: Option<PathBuf>,
) -> Result<(), String> {
    // Its mind.json says what is started, if only with a program of the machine.
    if !trust::is_given(world) {
        return Err(trust::REFUSED.into());
    }
    let (Program(program), Project(project)) = (world.resource(), world.resource());
    let (program, project) = (program.clone(), project.clone());
    let mut minds = world.resource_mut::<Minds>();
    if minds.worker.is_none() {
        let model = ModelFile::read(&project)?.ok_or("mind.json is gone")?;
        let worker = Worker::start(&program, &project, model);
        let worker = worker.map_err(|error| format!("the model can't be started: {error}"))?;
        minds.worker = Some(worker);
    }
    let worker = minds.worker.as_mut().expect("just made");
    let order = ToWorker::Answer {
        number,
        question,
        picture,
    };
    worker
        .tell(&order)
        .map_err(|error| format!("the model is gone: {error}"))
}

fn numbers_of(world: &World, id: Id) -> Vec<u64> {
    let pending = world.resource::<Minds>().pending.iter();
    let its = pending.filter(|(_, pending)| pending.id == id);
    its.map(|(number, _)| *number).collect()
}

/// Gives a question up.
pub fn stop(world: &mut World, number: u64) {
    let mut minds = world.resource_mut::<Minds>();
    let Some(pending) = minds.pending.remove(&number) else {
        return;
    };
    minds.arrived.retain(|(of, _)| *of != number);
    match pending.stage {
        Stage::Looking(picture, _) => picture.give_up(world),
        Stage::Asked(picture) => {
            picture.inspect(|picture| forget(picture));
            if let Some(worker) = &mut minds.worker {
                // One that is gone is noticed when it is read from.
                let _ = worker.tell(&ToWorker::Stop(number));
            }
        }
        Stage::Come | Stage::Played(_) => {}
    }
}

fn forget(picture: &Path) {
    // It is only a cache, in a directory that may go at any time.
    let _ = fs::remove_file(picture);
}

/// What came of a question: None while it is open.
pub fn outcome(world: &World, number: u64) -> Option<Result<String, String>> {
    let minds = world.resource::<Minds>();
    match (minds.over.get(&number), minds.pending.contains_key(&number)) {
        (Some(over), _) => Some(over.clone()),
        (None, true) => None,
        (None, false) => Some(Err("it was asked something else since".into())),
    }
}

/// Whether an answer is still under way from the model.
pub fn waits(world: &mut World) -> bool {
    collect(world);
    let mut pending = world.resource::<Minds>().pending.values();
    pending.any(|one| matches!(one.stage, Stage::Looking(..) | Stage::Asked(_)))
}

pub fn list(world: &World) -> Questions {
    let (Project(project), minds) = (world.resource(), world.resource::<Minds>());
    let (model, error) = match ModelFile::read(project) {
        Ok(model) => (model.map(|model| model.title()), None),
        Err(error) => (None, Some(error)),
    };
    let open = minds.pending.values().map(|one| Open {
        id: one.id,
        text: one.question.text.clone(),
        answer: one.text.clone(),
        ticks: world.resource::<Game>().tick() - one.since,
    });
    Questions {
        model,
        error,
        answers: minds.from.clone(),
        open: open.collect(),
    }
}

/// Goes on with the pictures, and takes what has come from the worker.
fn collect(world: &mut World) {
    if world.resource::<Minds>().pending.is_empty() {
        return;
    }
    let mut minds = world.resource_mut::<Minds>();
    let mut looking = Vec::new();
    for (number, one) in &mut minds.pending {
        if let Stage::Looking(..) = one.stage {
            looking.push((*number, std::mem::replace(&mut one.stage, Stage::Come)));
        }
    }
    for (number, stage) in looking {
        let Stage::Looking(picture, path) = stage else {
            continue;
        };
        let stage = match picture.go_on(world) {
            Err(picture) => Ok(Stage::Looking(Box::new(picture), path)),
            Ok(Err(error)) => Err(error.to_string()),
            Ok(Ok(_)) => {
                let question = world.resource::<Minds>().pending[&number].question.clone();
                let ordered = order(world, number, question, Some(path.clone()));
                ordered.map(|()| Stage::Asked(Some(path)))
            }
        };
        let mut minds = world.resource_mut::<Minds>();
        match stage {
            Ok(stage) => {
                let one = minds.pending.get_mut(&number).expect("it is looking");
                one.stage = stage;
                one.last = Instant::now();
            }
            Err(why) => minds.arrived.push((number, Heard::Failed(why))),
        }
    }

    let mut minds = world.resource_mut::<Minds>();
    let Minds {
        worker,
        pending,
        arrived,
        ..
    } = &mut *minds;
    let mut come = |number: u64, heard: Heard| {
        let Some(one) = pending.get_mut(&number) else {
            return;
        };
        one.last = Instant::now();
        if !matches!(heard, Heard::Said(_))
            && let Stage::Asked(picture) = std::mem::replace(&mut one.stage, Stage::Come)
        {
            picture.inspect(|picture| forget(picture));
        }
        arrived.push((number, heard));
    };
    let gone = match worker {
        None => Some("the model has ended"),
        Some(worker) => loop {
            match (worker.heard.get_mut().expect("nobody panics with it")).try_recv() {
                Ok(FromWorker { number, heard }) => come(number, heard),
                Err(TryRecvError::Empty) => break None,
                Err(TryRecvError::Disconnected) => break Some("the model has ended"),
            }
        },
    };
    let asked = |one: &Pending| matches!(one.stage, Stage::Asked(_));
    let is_stuck = pending.values().any(asked)
        && (pending.values().filter(|one| asked(one))).all(|one| one.last.elapsed() > PATIENCE);
    let gone = gone.or(is_stuck.then_some("the model says nothing any more"));
    if let Some(why) = gone {
        let lost = pending.iter().filter(|(_, one)| asked(one));
        let lost: Vec<u64> = lost.map(|(number, _)| *number).collect();
        for number in lost {
            pending.get_mut(&number).expect("just seen").stage = Stage::Come;
            arrived.push((number, Heard::Failed(why.into())));
        }
        // The next question starts another.
        *worker = None;
    }
}

/// Has a tick hear what has come by now. Before the inputs, the scripts and behaviours, which find what was said.
pub fn hear(world: &mut World) {
    collect(world);
    let now = world.resource::<Game>().tick();
    let mut minds = world.resource_mut::<Minds>();
    let mut heard = std::mem::take(&mut minds.arrived);
    for (number, one) in &mut minds.pending {
        while let Stage::Played(course) = &mut one.stage
            && let Some((_, part)) = course.pop_front_if(|(ticks, _)| *ticks <= now - one.since)
        {
            heard.push((*number, part));
        }
    }
    // The order in which two came at once is by chance, and not that of a recording.
    heard.sort_by_key(|(number, _)| *number);
    // Numbers are others in every game, and an entity has one open question at most.
    let heard = heard.into_iter().filter_map(|(number, part)| {
        let one = minds.pending.get(&number)?;
        Some((one.id, part))
    });
    let mut heard: Vec<(Id, Heard)> = heard.collect();
    replay::listen(world, &mut heard);
    for (id, part) in heard {
        // One that a replay has too many makes its end another.
        let Some(number) = numbers_of(world, id).first().copied() else {
            continue;
        };
        let mut minds = world.resource_mut::<Minds>();
        let Minds { reel, pending, .. } = &mut *minds;
        let Some(one) = pending.get(&number) else {
            continue;
        };
        if let Reel::Recording(recorder) = reel
            && let Err(error) = recorder.heard(number, now - one.since, &part)
        {
            signal::tell(world, format!("the answers can't be recorded: {error}"));
        }
        take_in(world, number, part);
    }

    // Those whose entity is gone, and those that came back with their cell and whose question is not there any more.
    let ids = world.resource::<Ids>();
    let pending = world.resource::<Minds>().pending.iter();
    let gone = pending.filter(|(_, one)| ids.get(one.id).is_none());
    let gone: Vec<u64> = gone.map(|(number, _)| *number).collect();
    gone.into_iter().for_each(|number| stop(world, number));
    let mut all = world.query::<(&SceneId, &mut Dialogue)>();
    world.resource_scope(|world, minds: Mut<Minds>| {
        for (id, mut dialogue) in all.iter_mut(world) {
            let is_open = matches!(
                dialogue.state,
                DialogueState::Thinking | DialogueState::Speaking
            );
            if is_open && !minds.pending.values().any(|one| one.id == id.0) {
                dialogue.state = DialogueState::Speechless;
                dialogue.why = "it was interrupted".into();
            }
        }
    });
}

/// Puts a part of an answer into the Dialogue, and tells when it is whole.
fn take_in(world: &mut World, number: u64, part: Heard) {
    let mut minds = world.resource_mut::<Minds>();
    let one = minds.pending.get_mut(&number).expect("asked before");
    let id = one.id;
    let result = match part {
        Heard::Said(part) => {
            let is_first = one.text.is_empty();
            one.text += &part;
            let text = one.text.clone();
            if one.question.choices.is_empty() {
                speak(world, id, text, is_first);
            }
            return;
        }
        Heard::Failed(why) => Err(why),
        Heard::Done => {
            let text = one.text.trim();
            let same = |choice: &&String| choice.trim().eq_ignore_ascii_case(text);
            match (&one.question.choices[..], text) {
                (_, "") => Err("the model said nothing".into()),
                ([], text) => Ok((ANSWERED, text.to_owned())),
                (choices, text) => match choices.iter().find(same) {
                    Some(choice) => Ok((CHOSE, choice.clone())),
                    None => Err(format!(
                        "the model said {text:?}, which is none of {choices:?}"
                    )),
                },
            }
        }
    };
    minds.pending.remove(&number);
    let over = result.clone().map(|(_, text)| text);
    minds.over.insert(number, over);
    let Some(mut dialogue) = dialogue_of(world, id) else {
        return;
    };
    dialogue.state = match &result {
        Ok(_) => DialogueState::Silent,
        Err(_) => DialogueState::Speechless,
    };
    let (signal, data) = match result {
        Ok((signal, text)) => {
            if signal == CHOSE {
                dialogue.choice.clone_from(&text);
            }
            (signal, text)
        }
        Err(why) => {
            dialogue.why.clone_from(&why);
            (SPEECHLESS, why)
        }
    };
    signal::emit(world, id, signal, |_| json!(data)).expect("it has a Dialogue");
}

fn dialogue_of(world: &mut World, id: Id) -> Option<Mut<'_, Dialogue>> {
    let entity = world.resource::<Ids>().get(id)?;
    world.get_mut::<Dialogue>(entity)
}

/// The line that it speaks is the last one.
fn speak(world: &mut World, id: Id, text: String, is_first: bool) {
    let Some(entity) = world.resource::<Ids>().get(id) else {
        return;
    };
    let by = world.get::<Name>(entity).map(Name::to_string);
    let remembers = world
        .get::<Persona>(entity)
        .map(|persona| persona.remembers);
    let Some(mut dialogue) = world.get_mut::<Dialogue>(entity) else {
        return;
    };
    dialogue.state = DialogueState::Speaking;
    match dialogue.lines.last_mut().filter(|_| !is_first) {
        Some(line) => line.text = text,
        None => dialogue.lines.push(DialogueLine {
            by: by.unwrap_or_default(),
            text,
        }),
    }
    keep(&mut dialogue.lines, remembers.unwrap_or(u32::MAX));
}

fn keep(lines: &mut Vec<DialogueLine>, most: u32) {
    let over = lines.len().saturating_sub(most as usize);
    lines.drain(..over);
}
