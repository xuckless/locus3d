//! Animation graphs: which actions a model plays, and how they go over into one another, as data in a file of the project.
//! This part knows no world: it reads such a file, refuses what makes no sense, and says what follows from the parameters.
//! `animation` plays it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use bevy::prelude::*;
use locus_protocol::{Components, Id, ScriptError};
use serde::Deserialize;
use serde_json::json;

use crate::animation::matching::Matching;
use crate::animation::{self, RootMotion};
use crate::character::Stance;
use crate::data_file::{DataFile, get, is_path};
use crate::edit::Record;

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
    match is_path(&graph.file, ".json") {
        true => Ok(()),
        false => Err("an animation graph is a file's path inside the project, such as \"animations/player.json\"".into()),
    }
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
    /// In place of `actions`: goes from any moment of these to any other by what the character is to do.
    pub matching: Option<Matching>,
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
            matching: None,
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
            } else if let Some(matching) = &state.matching {
                if !first {
                    return wrong("only the first layer has matching");
                }
                let is_plain = state.actions.is_empty()
                    && state.speed == 1.0
                    && state.looped
                    && state.root_motion == RootMotion::Mesh;
                if !is_plain {
                    return wrong(
                        "matching stands in place of actions, speed, looped and root_motion",
                    );
                }
                matching.check().or_else(wrong)?;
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
        states.flat_map(State::names)
    }

    /// The names of all the bones it speaks of.
    pub fn bones(&self) -> impl Iterator<Item = &String> {
        let states = self.layers.iter().flat_map(|layer| &layer.states);
        let matched = states.filter_map(|state| state.matching.as_ref());
        let layers = self.layers.iter().flat_map(|layer| &layer.bones);
        layers.chain(matched.flat_map(Matching::bones))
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
    /// The actions that it plays.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        let matched = self.matching.iter().flat_map(|matching| &matching.actions);
        let mixed = self.actions.iter().map(|point| &point.action);
        mixed.chain(matched).map(String::as_str)
    }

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

/// As JSON has them.
pub fn numbers(numbers: &BTreeMap<String, f32>) -> Components {
    let numbers = numbers.iter();
    numbers
        .map(|(name, number)| (name.clone(), json!(number)))
        .collect()
}

impl DataFile for Graph {
    type User = AnimationGraph;

    fn name(user: &AnimationGraph) -> &str {
        &user.file
    }

    fn parse(text: &str) -> Result<Self, ScriptError> {
        let graph: Self = serde_json::from_str(text).map_err(|error| misread(&error))?;
        graph.check().map_err(|error| placed(text, error))?;
        Ok(graph)
    }

    fn names(&self) -> BTreeMap<String, Components> {
        [("parameters".into(), numbers(&self.parameters))].into()
    }

    fn suits(world: &World, project: &Path, _: Id, record: &Record) -> Result<(), String> {
        animation::check(world.resource(), project, &record.components)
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

/// Finds where in a file an error is that names what is wrong from the outside in: layer "Body": state "Walk": … . Behind
/// a semicolon it says what would be right.
pub fn placed(text: &str, error: String) -> ScriptError {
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

/// Sets parameters of an entity's graph, straight in the world.
pub fn animate(
    world: &mut World,
    entity: Entity,
    parameters: BTreeMap<String, f32>,
) -> Result<(), String> {
    let graph = world.get::<AnimationGraph>(entity);
    let file = &graph.ok_or("the entity has no AnimationGraph")?.file;
    let graph = get::<Graph>(world, file)?;
    (parameters.keys()).try_for_each(|name| graph.check_parameter(name))?;
    let mut graph = world
        .get_mut::<AnimationGraph>(entity)
        .expect("asked above");
    graph.parameters.extend(parameters);
    Ok(())
}
