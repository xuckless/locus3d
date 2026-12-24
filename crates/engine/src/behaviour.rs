//! What somebody does by itself, as a tree in a file of the project: ways to go on, tried in their order or by how much each
//! is worth, down to walking somewhere, waiting, and asking functions of its script.
//!
//! The tree is asked anew some times a second, from its top, in the ticks that the entity's id gives it. So what comes first
//! in it takes over as soon as its conditions hold, and whoever is no longer asked has stopped. Chance goes by the id and the
//! tick, so that a game repeats. What was asked and answered is in `Thoughts`, for people and agents to read.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use bevy::math::ops::powf;
use bevy::prelude::*;
use locus_protocol::{Ask, Components, Id, ScriptError};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::data_file::{self, DataFile, Files, is_path};
use crate::edit::Record;
use crate::graph::{self, AnimationGraph, known, misread, placed};
use crate::ids::{Ids, SceneId};
use crate::mode::Game;
use crate::nav::walk::{Goal, Navigator, PATIENCE, Route, RouteState};
use crate::origin::true_place;
use crate::senses::{Notice, NoticeState, Noticed};
use crate::{TICK_HZ, execute, mind, script, signal};

/// What the files are called, so that they are told from other JSON.
pub const ENDING: &str = ".behaviour.json";
/// Ticks between two times that the tree is asked.
const EVERY: u64 = 6;
/// The way it is on is worth so much more, or it would go to and fro between two that are worth the same.
const KEEP: f32 = 0.1;

/// Acts by itself while the game runs, by a file of the project that holds a tree of what to do and when. `Thoughts` tells
/// what it is at and why.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform, Thoughts, Mind)]
pub struct Behaviour {
    /// Its path in the project, such as "behaviours/guard.behaviour.json".
    pub file: String,
    /// The numbers that its conditions go by, such as "health". One that is not here is as the file has it.
    pub values: BTreeMap<String, f32>,
    /// The places that the file calls by a name, such as "round": entities that stand there, in the order it goes to them.
    pub marks: BTreeMap<String, Vec<u64>>,
}

/// What a `Behaviour` thinks just now. The engine writes it.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Thoughts {
    /// Where in the world it was when it began.
    pub home: Option<Vec3>,
    /// The id of whom it is about, of those that it has noticed.
    pub noticed: Option<u64>,
    /// All that was asked the last time, in this order.
    pub steps: Vec<Thought>,
}

#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Thought {
    /// How far below the top.
    pub depth: u32,
    pub what: String,
    pub answer: Answer,
    /// Why it was not done, if that is not to be seen.
    pub why: String,
    /// What it was worth beside the others of a "best".
    pub score: Option<f32>,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum Answer {
    #[default]
    Failed,
    Done,
    /// It is at it.
    Running,
    /// Another was worth more.
    Passed,
}

pub fn check_component(behaviour: &mut Behaviour) -> Result<(), String> {
    match is_path(&behaviour.file, ENDING) {
        true => Ok(()),
        false => Err(format!(
            "a behaviour is a file's path inside the project that ends in {ENDING}, such as \"behaviours/guard{ENDING}\""
        )),
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tree {
    /// By name, with what each begins with.
    values: BTreeMap<String, f32>,
    #[serde(rename = "do")]
    root: Node,
}

/// One thing to do. It has exactly one of the fields that say what; the others say when and how.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Node {
    name: String,
    /// All of these have to be so, from the beginning until it is done.
    when: Vec<Test>,
    /// Below a "best": how much it is worth, these multiplied.
    score: Vec<Worth>,
    /// It fails when it takes longer, in seconds.
    limit: Option<f32>,
    /// So many seconds after it ended it can't begin again.
    rest: f32,

    /// The first that does not fail. While a later one is at it, those before it are asked again.
    first: Option<Vec<Node>>,
    /// One after the other, until one fails.
    all: Option<Vec<Node>>,
    /// That which is worth most; if it fails the next.
    best: Option<Vec<Node>>,
    /// One by chance.
    any: Option<Vec<Node>>,
    go: Option<To>,
    /// Of the full speed, and how near is there. As its Navigator has it, if not given.
    speed: Option<f32>,
    near: Option<f32>,
    wait: Option<Span>,
    /// A function of its script.
    call: Option<String>,
    with: Value,
    /// A signal, with the id of whom it is about.
    emit: Option<String>,
    /// Parameters of its AnimationGraph or that of its model.
    animate: Option<BTreeMap<String, f32>>,
    set: Option<BTreeMap<String, f32>>,
    /// What the language model is asked that speaks for it. Alone, it says something.
    ask: Option<String>,
    /// That of these whose name the model answers to `ask`.
    choose: Option<Vec<Node>>,
    /// The model gets a picture of what is before its eyes.
    sees: bool,

    /// Its place in the tree, from the top down.
    #[serde(skip)]
    number: u16,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum To {
    /// Whom it has noticed, or where that was last.
    Noticed,
    Home,
    /// The next of those that its Behaviour has by this name.
    Mark(String),
    /// Somewhere no farther than this from its home, in metres.
    Wander(f32),
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(untagged, expecting = "seconds, or two numbers that they are between")]
enum Span {
    Of(f32),
    Between(f32, f32),
}

/// A condition: "noticed", "value", "call" or "chance".
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Test {
    /// Somebody of this side; "" is any. What it does then is about them.
    noticed: Option<String>,
    /// Without it, Present or Remembered.
    state: Option<NoticeState>,
    /// In metres.
    within: Option<f32>,
    value: Option<String>,
    above: Option<f32>,
    below: Option<f32>,
    call: Option<String>,
    with: Value,
    /// From 0 to 1, drawn when it would begin.
    chance: Option<f32>,
    not: bool,
}

/// A number made one from 0 to 1.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Worth {
    value: Option<String>,
    /// How certain it is of somebody of this side.
    noticed: Option<String>,
    /// How far away in metres somebody of this side is.
    distance: Option<String>,
    call: Option<String>,
    with: Value,
    /// Counts as 0, and what counts as 1. It may be the greater one.
    from: f32,
    to: f32,
    /// Above 1 only the higher ones count for much, below 1 the low ones do too.
    power: f32,
}

impl Default for Worth {
    fn default() -> Self {
        Self {
            value: None,
            noticed: None,
            distance: None,
            call: None,
            with: Value::Null,
            from: 0.0,
            to: 1.0,
            power: 1.0,
        }
    }
}

/// Which one of these there is; there must be one.
fn one_of<const N: usize>(
    what: &str,
    all: [(&'static str, bool); N],
) -> Result<&'static str, String> {
    let given: Vec<&str> = all
        .iter()
        .filter(|(_, given)| *given)
        .map(|(name, _)| *name)
        .collect();
    match given[..] {
        [one] => Ok(all
            .into_iter()
            .find(|(name, _)| *name == one)
            .expect("one of them")
            .0),
        _ => Err(format!(
            "{what} says exactly one thing, here {given:?}; one of {:?}",
            all.map(|(name, _)| name)
        )),
    }
}

impl Node {
    fn kind(&self) -> Result<&'static str, String> {
        one_of(
            "each thing to do",
            [
                ("first", self.first.is_some()),
                ("all", self.all.is_some()),
                ("best", self.best.is_some()),
                ("any", self.any.is_some()),
                ("go", self.go.is_some()),
                ("wait", self.wait.is_some()),
                ("call", self.call.is_some()),
                ("emit", self.emit.is_some()),
                ("animate", self.animate.is_some()),
                ("set", self.set.is_some()),
                ("ask", self.ask.is_some() && self.choose.is_none()),
                ("choose", self.choose.is_some()),
            ],
        )
    }

    fn children(&self) -> &[Node] {
        let all = [&self.first, &self.all, &self.best, &self.any, &self.choose];
        all.into_iter().flatten().next().map_or(&[], Vec::as_slice)
    }

    fn children_mut(&mut self) -> &mut [Node] {
        let all = [
            &mut self.first,
            &mut self.all,
            &mut self.best,
            &mut self.any,
            &mut self.choose,
        ];
        all.into_iter()
            .flatten()
            .next()
            .map_or(&mut [], Vec::as_mut_slice)
    }

    /// Numbers it and all below, and gives the next number.
    fn count(&mut self, number: u16) -> u16 {
        self.number = number;
        let children = self.children_mut().iter_mut();
        children.fold(number.saturating_add(1), |next, child| child.count(next))
    }

    /// How it is called in thoughts and errors.
    fn title(&self) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        match (&self.go, &self.wait, &self.call, &self.emit) {
            (Some(To::Mark(name)), ..) => format!("go to {name}"),
            (Some(To::Wander(_)), ..) => "wander".into(),
            (Some(To::Home), ..) => "go home".into(),
            (Some(To::Noticed), ..) => "go to whom it noticed".into(),
            (_, Some(_), ..) => "wait".into(),
            (_, _, Some(name), _) => format!("call {name}"),
            (_, _, _, Some(name)) => format!("emit {name}"),
            _ => self.kind().unwrap_or("nothing").into(),
        }
    }

    fn check(&self, tree: &Tree) -> Result<(), String> {
        let kind = self.kind()?;
        let value = |name: &String| known("value", name, tree.values.keys().map(String::as_str));
        let span = match self.wait {
            Some(Span::Of(seconds)) => seconds >= 0.0,
            Some(Span::Between(least, most)) => 0.0 <= least && least <= most,
            None => true,
        };
        let rows = [
            (
                kind != "best" || self.children().iter().all(|child| !child.score.is_empty()),
                "each below a \"best\" has a \"score\", such as [{\"value\": \"hunger\"}]",
            ),
            (span, "a wait is seconds from 0 on, the lesser number first"),
            (
                self.speed.is_none_or(|speed| (0.0..=1.0).contains(&speed)),
                "speed is from 0 to 1",
            ),
            (
                self.near.is_none_or(|near| near >= 0.0),
                "near is not below 0",
            ),
            (
                self.rest >= 0.0 && self.limit.is_none_or(|limit| limit > 0.0),
                "rest is not below 0, and limit is above",
            ),
            (
                self.ask.is_some() || self.choose.is_none() && !self.sees,
                "choose and sees go with \"ask\", what the model is asked",
            ),
            (
                (self.choose.as_ref()).is_none_or(|all| all.len() > 1 && !has_twice(all)),
                "a \"choose\" has two or more to choose from, each with another name",
            ),
            (
                self.go.is_some() || self.speed.is_none() && self.near.is_none(),
                "speed and near go with \"go\"",
            ),
        ];
        if let Some((_, right)) = rows.iter().find(|(fits, _)| !fits) {
            return Err((*right).into());
        }
        self.set
            .iter()
            .flat_map(BTreeMap::keys)
            .try_for_each(value)?;
        for test in &self.when {
            test.kind()?;
            test.value.iter().try_for_each(value)?;
        }
        for worth in &self.score {
            worth.kind()?;
            worth.value.iter().try_for_each(value)?;
            if worth.from == worth.to || worth.power <= 0.0 {
                return Err("a score goes from one number to another, with a power above 0".into());
            }
        }
        for child in self.children() {
            let within = |error| format!("{:?}: {error}", child.title());
            child.check(tree).map_err(within)?;
        }
        Ok(())
    }

    /// Itself and all below it.
    fn each<'a>(&'a self, to: &mut dyn FnMut(&'a Node)) {
        to(self);
        self.children().iter().for_each(|child| child.each(to));
    }
}

/// Whether two of them are called the same.
fn has_twice(all: &[Node]) -> bool {
    let names: BTreeSet<String> = all.iter().map(Node::title).collect();
    names.len() < all.len()
}

impl Test {
    fn kind(&self) -> Result<&'static str, String> {
        one_of(
            "a condition",
            [
                ("noticed", self.noticed.is_some()),
                ("value", self.value.is_some()),
                ("call", self.call.is_some()),
                ("chance", self.chance.is_some()),
            ],
        )
    }
}

impl Worth {
    fn kind(&self) -> Result<&'static str, String> {
        one_of(
            "a score",
            [
                ("value", self.value.is_some()),
                ("noticed", self.noticed.is_some()),
                ("distance", self.distance.is_some()),
                ("call", self.call.is_some()),
            ],
        )
    }
}

/// Refuses one that names what its file does not have. `get` is where the file comes from.
fn check_with(
    behaviour: &Value,
    get: impl FnOnce(&str) -> Result<Arc<Tree>, String>,
) -> Result<(), String> {
    let file = behaviour["file"].as_str().filter(|file| !file.is_empty());
    let Some(file) = file else { return Ok(()) };
    let tree = get(file)?;
    let mut given = behaviour["values"].as_object().into_iter().flatten();
    given.try_for_each(|(name, _)| known("value", name, tree.values.keys().map(String::as_str)))
}

/// The same for a value that a script gives in the game, by the file as it is in use.
pub fn check_given(world: &World, behaviour: &Value) -> Result<(), String> {
    check_with(behaviour, |file| data_file::get(world, file))
}

/// Refuses an entity whose Behaviour names a file that is not there or wrong, or what the file does not have.
pub fn check(project: &Path, components: &Components) -> Result<(), String> {
    let behaviour = components.get("Behaviour").unwrap_or(&Value::Null);
    check_with(behaviour, |file| data_file::read(project, file))
}

impl DataFile for Tree {
    type User = Behaviour;

    fn name(user: &Behaviour) -> &str {
        &user.file
    }

    fn parse(text: &str) -> Result<Self, ScriptError> {
        let mut tree: Self = serde_json::from_str(text).map_err(|error| misread(&error))?;
        let within = |error| format!("{:?}: {error}", tree.root.title());
        let checked = tree.root.check(&tree).map_err(within);
        checked.map_err(|error| placed(text, error))?;
        tree.root.count(0);
        Ok(tree)
    }

    fn names(&self) -> BTreeMap<String, Components> {
        let mut marks = Components::new();
        self.root.each(&mut |node| {
            if let Some(To::Mark(name)) = &node.go {
                marks.insert(name.clone(), json!([]));
            }
        });
        let values = graph::numbers(&self.values);
        [("values".into(), values), ("marks".into(), marks)].into()
    }

    fn suits(world: &World, _: &Path, id: Id, record: &Record) -> Result<(), String> {
        let has = |name: &str| record.components.contains_key(name);
        let behaviour = &record.components["Behaviour"];
        let file = behaviour["file"].as_str().unwrap_or_default();
        let tree = data_file::get::<Self>(world, file)?;
        check_given(world, behaviour)?;
        let mut wrong = None;
        tree.root.each(&mut |node| {
            let title = node.title();
            let mut say = |fits: bool, text: String| {
                if !fits && wrong.is_none() {
                    wrong = Some(format!("{title:?}: entity {} {text}", id.0));
                }
            };
            let tests = || node.when.iter();
            let worths = || node.score.iter();
            let notices = tests().any(|test| test.noticed.is_some())
                || worths().any(|worth| worth.noticed.is_some() || worth.distance.is_some());
            say(
                !notices || has("Senses"),
                "has no Senses to notice anybody".into(),
            );
            say(
                node.ask.is_none() || has("Persona"),
                "has no Persona for a model to speak for".into(),
            );
            say(
                node.go.is_none() || has("Navigator"),
                "has no Navigator to go by".into(),
            );
            if let Some(To::Mark(name)) = &node.go {
                let marks = &behaviour["marks"][name];
                let there = marks.as_array().is_some_and(|marks| !marks.is_empty());
                say(
                    there,
                    format!("has no {name:?} in the marks of its Behaviour"),
                );
            }
            let calls = tests().filter_map(|test| test.call.as_ref());
            let calls = calls.chain(worths().filter_map(|worth| worth.call.as_ref()));
            for function in calls.chain(&node.call) {
                let lacks = script::lacks(world, id, function);
                say(
                    lacks.is_none(),
                    format!("can't be asked: {}", lacks.unwrap_or_default()),
                );
            }
        });
        wrong.map_or(Ok(()), Err)
    }
}

/// What it is in the middle of. It follows from the scene and the ticks, and is in no file.
#[derive(Component, Default)]
struct Mind {
    /// The tree that the numbers below are of.
    tree: Option<Arc<Tree>>,
    /// By the numbers of the nodes.
    running: BTreeMap<u16, Run>,
    /// Those that rest, and until which tick.
    rests: BTreeMap<u16, u64>,
    /// Which of the marks of a name is the next.
    marks: BTreeMap<String, usize>,
    /// Whether its Navigator has a goal from here.
    goes: bool,
}

struct Run {
    since: u64,
    /// The last tick that it was asked.
    asked: u64,
    /// Which child it is at.
    at: usize,
    /// To the model, while there is no answer.
    question: Option<u64>,
    /// When a wait is over, or its Navigator surely has the goal and no longer tells of the last one.
    until: u64,
    goal: Goal,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Files<Tree>>()
        .add_systems(PreUpdate, data_file::refresh::<Tree>.before(execute::work))
        .add_systems(FixedUpdate, think.after(script::tick));
}

/// A game begins: what they are in the middle of is of the last one.
pub fn begin(world: &mut World) {
    for mut mind in world.query::<&mut Mind>().iter_mut(world) {
        *mind = default();
    }
}

fn think(world: &mut World) {
    let now = world.resource::<Game>().tick();
    let mut all = world.query::<(&SceneId, Entity, &Behaviour)>();
    let mut all: Vec<(Id, Entity, Behaviour)> = (all.iter(world))
        .filter(|(id, _, behaviour)| {
            (now + id.0.0).is_multiple_of(EVERY) && !behaviour.file.is_empty()
        })
        .map(|(id, entity, behaviour)| (id.0, entity, behaviour.clone()))
        .collect();
    all.sort_unstable_by_key(|(id, ..)| *id);
    for (id, entity, behaviour) in all {
        // What was asked before it may have taken it away.
        let Some(mut mind) = world.get_mut::<Mind>(entity) else {
            continue;
        };
        let mut mind = std::mem::take(&mut *mind);
        let Ok(tree) = data_file::get::<Tree>(world, &behaviour.file) else {
            continue;
        };
        if !mind
            .tree
            .as_ref()
            .is_some_and(|old| Arc::ptr_eq(old, &tree))
        {
            // Another file, or a new version: its numbers are others.
            mind = Mind {
                tree: Some(tree.clone()),
                goes: mind.goes,
                ..default()
            };
        }
        let home = world
            .get::<Thoughts>(entity)
            .and_then(|thoughts| thoughts.home);
        let here = || true_place(world, entity).translation.as_vec3();
        let mut thinking = Thinking {
            home: home.unwrap_or_else(here),
            values: tree
                .values
                .clone()
                .into_iter()
                .chain(behaviour.values)
                .collect(),
            marks: behaviour.marks,
            world,
            id,
            entity,
            now,
            mind,
            noticed: None,
            goal: None,
            steps: Vec::new(),
        };
        if tree.root.kind().is_ok() {
            thinking.ask(&tree.root, 0, None);
        }
        thinking.carry_out();
    }
}

/// One entity while its tree is asked.
struct Thinking<'a> {
    world: &'a mut World,
    id: Id,
    entity: Entity,
    now: u64,
    mind: Mind,
    home: Vec3,
    values: BTreeMap<String, f32>,
    marks: BTreeMap<String, Vec<u64>>,
    noticed: Option<Notice>,
    /// Where it goes now, with the speed and how near.
    goal: Option<(Goal, Option<f32>, Option<f32>)>,
    steps: Vec<Thought>,
}

fn ticks(seconds: f32) -> u64 {
    (seconds * TICK_HZ as f32).round() as u64
}

impl Thinking<'_> {
    /// From 0 to 1, by who asks, when and what for. SplitMix64 (Sebastiano Vigna, public domain).
    fn chance(&self, number: u16, turn: u64) -> f32 {
        let mix = |seed: u64| {
            let seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let seed = (seed ^ (seed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            let seed = (seed ^ (seed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            seed ^ (seed >> 31)
        };
        let seed = [self.id.0, self.now, u64::from(number), turn];
        let mixed = seed.into_iter().fold(0, |mixed, part| mix(mixed ^ part));
        (mixed >> 40) as f32 / (1u64 << 24) as f32
    }

    fn here(&self) -> Vec3 {
        true_place(self.world, self.entity).translation.as_vec3()
    }

    /// The most certain one of a side.
    fn about(&self, side: &str) -> impl Iterator<Item = &Notice> {
        let noticed = self.world.get::<Noticed>(self.entity);
        let all = noticed.into_iter().flat_map(|noticed| &noticed.0);
        all.filter(move |notice| side.is_empty() || notice.side == side)
    }

    /// Asks a function of its script.
    fn call(&mut self, function: &str, data: Value) -> Result<Value, String> {
        let answer = script::ask(self.world, self.id, function, data);
        if let Err(error) = &answer {
            signal::tell(
                self.world,
                format!("entity {}: {function}: {error}", self.id.0),
            );
        }
        answer
    }

    /// Why a condition does not hold.
    fn test(&mut self, test: &Test, number: u16, turn: usize, fresh: bool) -> Result<(), String> {
        let mut found = None;
        let (holds, why) = if let Some(side) = &test.noticed {
            let here = self.here();
            let fits = |notice: &&Notice| {
                let state = match test.state {
                    Some(state) => notice.state == state,
                    None => notice.state != NoticeState::Suspected,
                };
                state
                    && test
                        .within
                        .is_none_or(|within| notice.place.distance(here) <= within)
            };
            found = self.about(side).find(fits).cloned();
            let whom = if side.is_empty() { "anybody" } else { side };
            (found.is_some(), format!("noticed {whom}"))
        } else if let Some(name) = &test.value {
            let value = self.values[name];
            let holds = test.above.is_none_or(|above| value > above)
                && test.below.is_none_or(|below| value < below);
            (holds, format!("{name} is {value}"))
        } else if let Some(function) = &test.call {
            let data =
                json!({"noticed": self.noticed.as_ref().map(|one| one.entity), "with": test.with});
            let answer = self.call(function, data)?;
            (answer == true, format!("{function} says {answer}"))
        } else {
            let chance = test.chance.unwrap_or_default();
            let drawn = self.chance(number, turn as u64);
            (!fresh || drawn < chance, format!("a chance of {chance}"))
        };
        if holds == test.not {
            return Err(match (test.not, test.noticed.is_some()) {
                (false, true) => format!("has not {why}"),
                (true, true) => format!("has {why}"),
                _ => why,
            });
        }
        if found.is_some() {
            self.noticed = found;
        }
        Ok(())
    }

    fn worth(&mut self, node: &Node) -> f32 {
        let here = self.here();
        let mut whole = 1.0;
        for worth in &node.score {
            let side = worth.noticed.as_ref().or(worth.distance.as_ref());
            let number = if let Some(name) = &worth.value {
                Some(self.values[name])
            } else if let Some(side) = side {
                self.about(side).next().map(|notice| match worth.distance {
                    Some(_) => notice.place.distance(here),
                    None => notice.certainty,
                })
            } else {
                let function = worth.call.as_deref().unwrap_or_default();
                let answer = self.call(function, json!({"with": worth.with}));
                answer
                    .ok()
                    .and_then(|answer| answer.as_f64())
                    .map(|number| number as f32)
            };
            // Without anybody there it is worth nothing.
            let part = number.map_or(0.0, |number| {
                (number - worth.from) / (worth.to - worth.from)
            });
            whole *= powf(part.clamp(0.0, 1.0), worth.power);
        }
        whole
    }

    fn ask(&mut self, node: &Node, depth: u32, score: Option<f32>) -> Answer {
        let step = self.steps.len();
        self.steps.push(Thought {
            depth,
            what: node.title(),
            score,
            ..default()
        });
        let (answer, why) = match self.begin(node) {
            Ok(fresh) => {
                let answer = self.go_on(node, depth, fresh);
                answer.unwrap_or_else(|why| (Answer::Failed, why))
            }
            Err(why) => (Answer::Failed, why),
        };
        if answer != Answer::Running {
            self.end(node);
        }
        self.steps[step].answer = answer;
        self.steps[step].why = why;
        answer
    }

    /// Whether it may do this now, and if so whether it begins just now.
    fn begin(&mut self, node: &Node) -> Result<bool, String> {
        let (number, now) = (node.number, self.now);
        let fresh = !self.mind.running.contains_key(&number);
        if let Some(until) = self.mind.rests.get(&number)
            && *until > now
        {
            let left = (until - now) as f32 / TICK_HZ as f32;
            return Err(format!("rests for {left:.1} s"));
        }
        for (turn, test) in node.when.iter().enumerate() {
            self.test(test, number, turn, fresh)?;
        }
        let run = self.mind.running.entry(number).or_insert(Run {
            since: now,
            asked: now,
            at: 0,
            until: 0,
            goal: Goal::None,
            question: None,
        });
        run.asked = now;
        match node.limit {
            Some(limit) if now - run.since > ticks(limit) => {
                Err(format!("took longer than {limit} s"))
            }
            _ => Ok(fresh),
        }
    }

    /// It is over, or something else has taken over.
    fn end(&mut self, node: &Node) {
        let Some(run) = self.mind.running.remove(&node.number) else {
            return;
        };
        if let Some(question) = run.question {
            mind::stop(self.world, question);
        }
        if node.rest > 0.0 {
            let until = self.now + ticks(node.rest);
            self.mind.rests.insert(node.number, until);
        }
    }

    fn run(&mut self, node: &Node) -> &mut Run {
        (self.mind.running.get_mut(&node.number)).expect("it has begun")
    }

    /// The answer, with why if it is not to be seen from what is below.
    fn go_on(&mut self, node: &Node, depth: u32, fresh: bool) -> Result<(Answer, String), String> {
        let plain = |answer: Answer| Ok((answer, String::new()));
        let below = depth + 1;
        if let Some(children) = &node.first {
            for child in children {
                match self.ask(child, below, None) {
                    Answer::Failed => {}
                    answer => return plain(answer),
                }
            }
            plain(Answer::Failed)
        } else if let Some(children) = &node.all {
            while let Some(child) = children.get(self.run(node).at) {
                match self.ask(child, below, None) {
                    Answer::Done => self.run(node).at += 1,
                    answer => return plain(answer),
                }
            }
            plain(Answer::Done)
        } else if let Some(children) = &node.best {
            let mut worths: Vec<(f32, usize)> = Vec::new();
            for (at, child) in children.iter().enumerate() {
                let keep = if self.mind.running.contains_key(&child.number) {
                    KEEP
                } else {
                    0.0
                };
                let worth = self.worth(child);
                worths.push((if worth > 0.0 { worth + keep } else { 0.0 }, at));
            }
            worths.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
            let mut answer = Answer::Failed;
            for (worth, at) in worths {
                let child = &children[at];
                if worth > 0.0 && answer == Answer::Failed {
                    answer = self.ask(child, below, Some(worth));
                } else {
                    self.steps.push(Thought {
                        depth: below,
                        what: child.title(),
                        answer: Answer::Passed,
                        score: Some(worth),
                        ..default()
                    });
                }
            }
            plain(answer)
        } else if let Some(children) = &node.any {
            if fresh {
                let drawn = self.chance(node.number, children.len() as u64);
                self.run(node).at = (drawn * children.len() as f32) as usize;
            }
            let at = self.run(node).at;
            let child = children.get(at).ok_or("it has nothing to choose from")?;
            let answer = self.ask(child, below, None);
            plain(answer)
        } else if let Some(to) = &node.go {
            self.go(node, to, fresh)
        } else if let Some(span) = node.wait {
            if fresh {
                let seconds = match span {
                    Span::Of(seconds) => seconds,
                    Span::Between(least, most) => {
                        least + (most - least) * self.chance(node.number, 0)
                    }
                };
                self.run(node).until = self.now + ticks(seconds);
            }
            match self.run(node).until.checked_sub(self.now) {
                None | Some(0) => plain(Answer::Done),
                Some(left) => Ok((
                    Answer::Running,
                    format!("{:.1} s left", left as f32 / TICK_HZ as f32),
                )),
            }
        } else if let Some(function) = &node.call {
            let seconds = (self.now - self.run(node).since) as f32 / TICK_HZ as f32;
            let data = json!({
                "first": fresh,
                "seconds": seconds,
                "noticed": self.noticed.as_ref().map(|one| one.entity),
                "with": node.with,
            });
            match self.call(function, data)? {
                Value::Null | Value::Bool(true) => plain(Answer::Done),
                Value::Bool(false) => plain(Answer::Failed),
                Value::String(text) if text == "running" => plain(Answer::Running),
                other => {
                    let text = format!(
                        "{function} answers {other}; it is true or nothing when done, false when it failed, or \"running\""
                    );
                    signal::tell(self.world, format!("entity {}: {text}", self.id.0));
                    Err(text)
                }
            }
        } else if let Some(text) = &node.ask {
            self.ask_model(node, text, below, fresh)
        } else if let Some(name) = &node.emit {
            let about = self.noticed.as_ref().map(|one| one.entity);
            signal::emit(self.world, self.id, name, |_| json!(about))
                .map_err(|error| error.to_string())?;
            plain(Answer::Done)
        } else if let Some(parameters) = &node.animate {
            let mut below = vec![self.entity];
            let mut found = None;
            while let (None, Some(entity)) = (found, below.pop()) {
                found = self.world.get::<AnimationGraph>(entity).map(|_| entity);
                let children = self.world.get::<Children>(entity).into_iter().flatten();
                below.extend(children.copied());
            }
            let entity = found.ok_or("neither it nor what is below it has an AnimationGraph")?;
            graph::animate(self.world, entity, parameters.clone())?;
            plain(Answer::Done)
        } else {
            for (name, value) in node.set.iter().flatten() {
                self.values.insert(name.clone(), *value);
                if let Some(mut behaviour) = self.world.get_mut::<Behaviour>(self.entity) {
                    behaviour.values.insert(name.clone(), *value);
                }
            }
            plain(Answer::Done)
        }
    }

    fn ask_model(
        &mut self,
        node: &Node,
        text: &str,
        below: u32,
        fresh: bool,
    ) -> Result<(Answer, String), String> {
        let children = node.children();
        if fresh {
            let ask = Ask {
                text: text.into(),
                by: String::new(),
                choices: children.iter().map(Node::title).collect(),
                sees: node.sees,
                words: 40,
            };
            let number = mind::ask(self.world, self.id, ask).map_err(|error| error.to_string())?;
            self.run(node).question = Some(number);
        }
        if let Some(number) = self.run(node).question {
            let Some(answer) = mind::outcome(self.world, number) else {
                return Ok((Answer::Running, "the model has not answered yet".into()));
            };
            self.run(node).question = None;
            let answer = answer?;
            let chosen = children.iter().position(|child| child.title() == answer);
            self.run(node).at = chosen.unwrap_or_default();
        }
        match children.get(self.run(node).at) {
            Some(child) => Ok((self.ask(child, below, None), String::new())),
            None => Ok((Answer::Done, String::new())),
        }
    }

    fn go(&mut self, node: &Node, to: &To, fresh: bool) -> Result<(Answer, String), String> {
        let goal = match to {
            To::Noticed => {
                let one = self.noticed.as_ref().ok_or("nobody was noticed")?;
                match one.state {
                    NoticeState::Present => Goal::Entity(one.entity),
                    _ => Goal::Place(one.place),
                }
            }
            To::Home => Goal::Place(self.home),
            // These two are chosen when it sets out.
            _ if !fresh => self.run(node).goal.clone(),
            To::Mark(name) => {
                let next = self.mind.marks.entry(name.clone()).or_default();
                let marks = self.marks.get(name).filter(|marks| !marks.is_empty());
                let marks = marks
                    .ok_or_else(|| format!("it has no {name:?} in the marks of its Behaviour"))?;
                Goal::Entity(marks[*next % marks.len()])
            }
            To::Wander(far) => {
                let turn = self.chance(node.number, 0) * std::f32::consts::TAU;
                // By the root, or most would be near the middle.
                let far = far * self.chance(node.number, 1).sqrt();
                Goal::Place(self.home + Quat::from_rotation_y(turn) * Vec3::X * far)
            }
        };
        if self.world.get::<Navigator>(self.entity).is_none() {
            return Err("it has no Navigator".into());
        }
        if let Goal::Entity(id) = goal
            && self.world.resource::<Ids>().get(Id(id)).is_none()
        {
            return Err(format!("there is no entity {id}"));
        }
        let now = self.now;
        let run = self.run(node);
        if fresh || run.goal != goal {
            run.goal = goal.clone();
            run.until = now + PATIENCE + 1;
        }
        let is_known = run.until <= now;
        self.goal = Some((goal.clone(), node.speed, node.near));
        let route = self
            .world
            .get::<Route>(self.entity)
            .cloned()
            .unwrap_or_default();
        match route.state {
            RouteState::Arrived | RouteState::Lost if !is_known => {
                Ok((Answer::Running, String::new()))
            }
            RouteState::Arrived => {
                if let To::Mark(name) = to {
                    *self.mind.marks.entry(name.clone()).or_default() += 1;
                }
                Ok((Answer::Done, String::new()))
            }
            RouteState::Lost => Err("no way leads there".into()),
            _ => Ok((Answer::Running, format!("{:.0} m left", route.metres))),
        }
    }

    /// Ends what was not asked any more, and tells its Navigator and whoever reads its thoughts.
    fn carry_out(mut self) {
        let tree = self.mind.tree.clone();
        let mut gone = Vec::new();
        if let Some(tree) = &tree {
            tree.root.each(&mut |node| {
                let run = self.mind.running.get(&node.number);
                if run.is_some_and(|run| run.asked < self.now) {
                    gone.push(node);
                }
            });
        }
        for node in gone {
            self.end(node);
        }
        let goes = self.goal.is_some();
        if (goes || self.mind.goes)
            && let Some(mut navigator) = self.world.get_mut::<Navigator>(self.entity)
        {
            let (goal, speed, near) = self.goal.unwrap_or((Goal::None, None, None));
            let wanted = Navigator {
                goal,
                speed: speed.unwrap_or(navigator.speed),
                distance: near.unwrap_or(navigator.distance),
            };
            navigator.set_if_neq(wanted);
        }
        self.mind.goes = goes;
        let thoughts = Thoughts {
            home: Some(self.home),
            noticed: self.noticed.map(|one| one.entity),
            steps: self.steps,
        };
        if let Some(mut old) = self.world.get_mut::<Thoughts>(self.entity) {
            old.set_if_neq(thoughts);
        }
        if let Some(mut mind) = self.world.get_mut::<Mind>(self.entity) {
            *mind = self.mind;
        }
    }
}
