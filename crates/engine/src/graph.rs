//! Animation graphs: which actions a model plays, and how they go over into one another, as data in a file of the project.
//! This part knows no world: it reads such a file, refuses what makes no sense, and says what follows from the parameters.
//! `animation` plays it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use bevy::prelude::*;
use locus_protocol::{Id, Level, ScriptError};
use serde::Deserialize;

use crate::animation::{self, RootMotion};
use crate::character::Stance;
use crate::edit;
use crate::ids::SceneId;
use crate::instance::{Stamp, Templates, stamp};
use crate::script::{Project, inside};
use crate::server;

/// Plays the entity's `Model` by an animation graph while the game runs: a file of the project that says which states
/// there are and what leads from one to the next. `AnimationState` tells where it is.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct AnimationGraph {
    /// Its path in the project, such as "animations/player.json".
    pub file: String,
    /// The numbers its states and transitions go by. One that is not here is as the file has it.
    pub parameters: BTreeMap<String, f32>,
}

pub fn check_component(graph: &mut AnimationGraph) -> Result<(), String> {
    let path = Path::new(&graph.file);
    // None yet: someone is about to choose it.
    if graph.file.is_empty()
        || inside(path)
            && path
                .extension()
                .is_some_and(|extension| extension == "json")
    {
        return Ok(());
    }
    Err("an animation graph is a file's path inside the project, such as \"animations/player.json\"".into())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Graph {
    /// By name, with the value each begins with.
    pub parameters: BTreeMap<String, f32>,
    /// Those that go back to that value once a tick has seen them, such as "strike".
    pub once: BTreeSet<String>,
    /// Those that are measured, in every tick, on the `Character` that the model is on or below.
    pub character: BTreeMap<String, Measure>,
    /// Each covers those before it, on its bones.
    pub layers: Vec<Layer>,
}

/// What a character's `Stance` tells.
#[derive(Clone, Copy, Debug, Deserialize)]
pub enum Measure {
    /// Along the ground, in metres a second: how fast it really gets on.
    Speed,
    /// Up, in metres a second; below 0 it falls.
    Rise,
    /// 1 in the air, 0 on the ground.
    Airborne,
    /// 1 or 0.
    Crouching,
}

impl Measure {
    pub fn of(self, stance: &Stance) -> f32 {
        match self {
            Self::Speed => stance.velocity.with_y(0.0).length(),
            Self::Rise => stance.velocity.y,
            Self::Airborne => f32::from(stance.ground.is_none()),
            Self::Crouching => f32::from(stance.crouching),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Layer {
    pub name: String,
    /// What it moves: these and all below them. Without any, the whole model.
    pub bones: Vec<String>,
    /// It begins in the first.
    pub states: Vec<State>,
    /// The first that fits is taken.
    pub transitions: Vec<Transition>,
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct State {
    pub name: String,
    /// Mixed by where the parameters in `along` are between them. A state without actions leaves the bones to the layers
    /// below, or as they were made.
    pub actions: Vec<Point>,
    /// None, one or two parameters.
    pub along: Vec<String>,
    pub speed: f32,
    pub looped: bool,
    pub root_motion: RootMotion,
}

impl Default for State {
    fn default() -> Self {
        Self {
            name: String::new(),
            actions: Vec::new(),
            along: Vec::new(),
            speed: 1.0,
            looped: true,
            root_motion: RootMotion::default(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Point {
    pub action: String,
    /// A number for each parameter in `along`.
    pub at: Vec<f32>,
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Transition {
    /// None: from every other state.
    pub from: Option<String>,
    pub to: String,
    /// All of these have to be so.
    pub when: BTreeMap<String, Range>,
    /// How much of the state has to be over, from 0 to 1, which is its end.
    pub after: Option<f32>,
    /// In seconds.
    pub fade: f32,
    /// Goes on at the same part of the way, and keeps to it during the fade, so that a left foot meets a left foot.
    pub in_step: bool,
}

impl Default for Transition {
    fn default() -> Self {
        Self {
            from: None,
            to: String::new(),
            when: BTreeMap::new(),
            after: None,
            fade: FADE,
            in_step: false,
        }
    }
}

/// In seconds, where nothing else is said.
pub const FADE: f32 = 0.2;

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Range {
    pub above: Option<f32>,
    pub below: Option<f32>,
}

/// Refuses a name that is not among those there are.
pub fn known<'a>(
    what: &str,
    name: &str,
    mut names: impl Iterator<Item = &'a str> + Clone,
) -> Result<(), String> {
    match names.clone().any(|known| known == name) {
        true => Ok(()),
        false => {
            let names: Vec<&str> = names.by_ref().collect();
            Err(format!("there is no {what} {name:?}; there are {names:?}"))
        }
    }
}

impl Graph {
    pub fn check_parameter(&self, name: &str) -> Result<(), String> {
        known(
            "parameter",
            name,
            self.parameters.keys().map(String::as_str),
        )
    }

    fn check(&self) -> Result<(), String> {
        if self.layers.is_empty() {
            return Err("it has no layers".into());
        }
        (self.once.iter().chain(self.character.keys()))
            .try_for_each(|name| self.check_parameter(name))?;
        for (index, layer) in self.layers.iter().enumerate() {
            let within = |error| format!("layer {:?}: {error}", layer.name);
            self.check_layer(layer, index == 0).map_err(within)?;
        }
        Ok(())
    }

    fn check_layer(&self, layer: &Layer, first: bool) -> Result<(), String> {
        let names = layer.states.iter().map(|state| state.name.as_str());
        if layer.states.is_empty() {
            return Err("it has no states".into());
        }
        for (index, state) in layer.states.iter().enumerate() {
            let wrong = |error: &str| Err(format!("state {:?}: {error}", state.name));
            for name in &state.along {
                self.check_parameter(name)?;
            }
            let places: Vec<&Vec<f32>> = state.actions.iter().map(|point| &point.at).collect();
            if state.name.is_empty() || names.clone().take(index).any(|name| name == state.name) {
                return wrong("a state has a name of its own");
            } else if state.along.len() > 2 {
                return wrong("it goes along two parameters at most");
            } else if places.iter().any(|at| at.len() != state.along.len()) {
                return wrong(
                    "the \"at\" of an action has a number for each parameter in \"along\"",
                );
            } else if (places.iter().enumerate()).any(|(index, at)| places[..index].contains(at)) {
                return wrong(
                    "two actions are at the same place: tell them apart by \"along\" and \"at\"",
                );
            } else if state.speed < 0.0 {
                return wrong("a speed is 0 or more");
            } else if !first && state.root_motion != RootMotion::Mesh {
                return wrong("only the first layer has root motion");
            }
        }
        for transition in &layer.transitions {
            let within = |error| format!("the transition to {:?}: {error}", transition.to);
            let from = transition.from.as_deref();
            (from.into_iter().chain([transition.to.as_str()]))
                .try_for_each(|name| known("state", name, names.clone()))
                .and_then(|()| {
                    let mut names = transition.when.keys();
                    names.try_for_each(|name| self.check_parameter(name))
                })
                .map_err(within)?;
            let lasts = |name| {
                layer
                    .states
                    .iter()
                    .any(|state| state.name == name && state.looped)
            };
            if transition.after.is_some() && from.is_none_or(lasts) {
                return Err(within(
                    "\"after\" takes a \"from\" with \"looped\": false".into(),
                ));
            }
            if transition.fade < 0.0 {
                return Err(within("a fade is 0 seconds or more".into()));
            }
        }
        Ok(())
    }

    /// The names of all the actions it plays.
    pub fn actions(&self) -> impl Iterator<Item = &str> {
        let states = self.layers.iter().flat_map(|layer| &layer.states);
        states.flat_map(|state| state.actions.iter().map(|point| point.action.as_str()))
    }

    /// The parameters with the values given in place of those in the file.
    pub fn values(&self, given: Option<&BTreeMap<String, f32>>) -> BTreeMap<String, f32> {
        let mut values = self.parameters.clone();
        values.extend(
            given
                .into_iter()
                .flatten()
                .map(|(name, value)| (name.clone(), *value)),
        );
        values
    }
}

impl Layer {
    pub fn state(&self, name: &str) -> Option<&State> {
        self.states.iter().find(|state| state.name == name)
    }

    /// The way on from a state of which this part is over.
    pub fn next(
        &self,
        state: &str,
        over: f64,
        values: &BTreeMap<String, f32>,
    ) -> Option<&Transition> {
        self.transitions.iter().find(|transition| {
            let from = transition.from.as_deref();
            from.unwrap_or(state) == state
                && transition.to != state
                && transition
                    .after
                    .is_none_or(|after| over >= f64::from(after))
                && transition.when.iter().all(|(name, range)| {
                    range.above.is_none_or(|above| values[name] > above)
                        && range.below.is_none_or(|below| values[name] < below)
                })
        })
    }
}

impl State {
    /// How much there is of each action; together 1. "Gradient band interpolation", from Rune Skovbo Johansen's thesis
    /// "Automated Semi-Procedural Animation for Character Locomotion" (2009): an action fades out on the way to every
    /// other. Along one parameter that is the straight line between the two next to it.
    pub fn weights(&self, values: &BTreeMap<String, f32>) -> Vec<f32> {
        let place = |numbers: &mut dyn Iterator<Item = f32>| {
            let mut next = || numbers.next().unwrap_or_default();
            vec2(next(), next())
        };
        let here = place(&mut self.along.iter().map(|name| values[name]));
        let points: Vec<Vec2> = (self.actions.iter())
            .map(|point| place(&mut point.at.iter().copied()))
            .collect();
        let weight = |point: &Vec2| {
            let others = points.iter().filter(|other| *other != point);
            let left = others.map(|other| {
                let way = other - point;
                1.0 - (here - point).dot(way) / way.length_squared()
            });
            left.fold(1.0, f32::min).max(0.0)
        };
        let weights: Vec<f32> = points.iter().map(weight).collect();
        let sum: f32 = weights.iter().sum();
        weights.iter().map(|weight| weight / sum).collect()
    }
}

/// The graphs in use, by file, each in the last version that made sense.
#[derive(Resource, Default)]
pub struct Graphs(BTreeMap<String, (Stamp, Arc<Graph>)>);

pub fn read(project: &Path, file: &str) -> Result<Arc<Graph>, String> {
    if file.is_empty() {
        return Err("the AnimationGraph names no file yet".into());
    }
    let text =
        fs::read_to_string(project.join(file)).map_err(|error| format!("{file}: {error}"))?;
    match parse(&text) {
        Ok(graph) => Ok(Arc::new(graph)),
        Err(error) => Err(told(file, &error)),
    }
}

/// What is wrong with a file and where, as the scripts say it.
pub fn told(file: &str, ScriptError { line, column, text }: &ScriptError) -> String {
    let place = [line, column].into_iter().flatten();
    let place: String = place.map(|number| format!(":{number}")).collect();
    format!("{file}{place}: {text}")
}

pub fn misread(error: &serde_json::Error) -> ScriptError {
    let place = format!(" at line {} column {}", error.line(), error.column());
    // What is wrong with the whole has no place.
    let is_placed = error.line() > 0;
    ScriptError {
        line: is_placed.then_some(error.line() as u32),
        column: is_placed.then_some(error.column().max(1) as u32),
        text: error.to_string().replace(&place, ""),
    }
}

fn parse(text: &str) -> Result<Graph, ScriptError> {
    let graph: Graph = serde_json::from_str(text).map_err(|error| misread(&error))?;
    graph.check().map_err(|error| placed(text, error))?;
    Ok(graph)
}

/// Finds where in a file an error is that names what is wrong from the outside in: layer "Body": state "Walk": … . Behind
/// a semicolon it says what would be right.
fn placed(text: &str, error: String) -> ScriptError {
    let named = error.split(';').next().unwrap_or_default();
    let names = named.split('"').skip(1).step_by(2);
    let at = names.fold(None, |at, name| {
        let from = at.unwrap_or(0);
        let found = text[from..].find(&format!("\"{name}\""));
        found.map(|found| from + found).or(at)
    });
    let before = at.map(|at| &text[..at]);
    ScriptError {
        line: before.map(|before| 1 + before.matches('\n').count() as u32),
        column: before.map(|before| {
            let line = before.rsplit('\n').next().unwrap_or_default();
            1 + line.chars().count() as u32
        }),
        text: error,
    }
}

/// The files in use, each with what is wrong with it now.
pub fn list(world: &mut World) -> Vec<locus_protocol::Graph> {
    let mut found = world.query::<(&SceneId, &AnimationGraph)>();
    let mut users: BTreeMap<String, Vec<Id>> = BTreeMap::new();
    for (id, graph) in (found.iter(world)).filter(|(_, graph)| !graph.file.is_empty()) {
        users.entry(graph.file.clone()).or_default().push(id.0);
    }
    let project = &world.resource::<Project>().0;
    let templates = world.resource::<Templates>();
    let wrong = |file: &str, entities: &[Id]| {
        let text = match fs::read_to_string(project.join(file)) {
            Ok(text) => text,
            Err(error) => return Some(placed("", error.to_string())),
        };
        parse(&text).err().or_else(|| {
            let records = entities.iter().filter_map(|id| edit::read(world, *id));
            let mut checked = records
                .map(|record| animation::check(templates, project, &record.components))
                .filter_map(Result::err);
            Some(placed(&text, checked.next()?))
        })
    };
    (users.into_iter())
        .map(|(file, mut entities)| {
            entities.sort_unstable();
            locus_protocol::Graph {
                error: wrong(&file, &entities),
                file,
                entities,
            }
        })
        .collect()
}

/// The graph of a file: the one in use, or as it is on the disk.
pub fn get(world: &World, file: &str) -> Result<Arc<Graph>, String> {
    match world.resource::<Graphs>().0.get(file) {
        Some((_, graph)) => Ok(graph.clone()),
        None => read(&world.resource::<Project>().0, file),
    }
}

/// Reads the files anew that changed, and those that came into use.
pub fn refresh(world: &mut World) {
    let mut users = world.query::<&AnimationGraph>();
    let used: BTreeSet<String> = (users.iter(world).map(|graph| graph.file.clone()))
        .filter(|file| !file.is_empty())
        .collect();
    let project = world.resource::<Project>().0.clone();
    let mut graphs = world.resource_mut::<Graphs>();
    graphs.0.retain(|file, _| used.contains(file));
    let mut said = Vec::new();
    for file in used {
        let now = stamp(&project, &file);
        let old = graphs.0.get_mut(&file);
        if old.as_ref().is_some_and(|(stamp, _)| *stamp == now) {
            continue;
        }
        match (read(&project, &file), old) {
            (Ok(graph), _) => drop(graphs.0.insert(file, (now, graph))),
            (Err(trouble), Some((stamp, _))) => {
                *stamp = now;
                said.push((file, format!("{trouble}. It stays as it was")));
            }
            // Refused when it was put there; gone or broken since.
            (Err(trouble), None) => {
                graphs.0.insert(file.clone(), (now, Arc::default()));
                said.push((file, format!("{trouble}. It does nothing")));
            }
        }
    }
    for (file, trouble) in said {
        server::say(world, Level::Error, &file, trouble);
    }
}

/// Sets parameters of an entity's graph, straight in the world.
pub fn animate(
    world: &mut World,
    entity: Entity,
    parameters: BTreeMap<String, f32>,
) -> Result<(), String> {
    let graph = world.get::<AnimationGraph>(entity);
    let file = &graph.ok_or("the entity has no AnimationGraph")?.file;
    let graph = get(world, file)?;
    (parameters.keys()).try_for_each(|name| graph.check_parameter(name))?;
    let mut graph = world
        .get_mut::<AnimationGraph>(entity)
        .expect("asked above");
    graph.parameters.extend(parameters);
    Ok(())
}
