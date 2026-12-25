//! Motion matching: a state of an animation graph that, a few times a second, looks through all moments of its actions for
//! the one that goes on best from this pose to where the character is about to go, and goes on from there. No transitions
//! are written.
//!
//! After Motion-Matching by Daniel Holden, commit 57b7250 (database.h, spring.h and controller.cpp;
//! https://github.com/orangeduck/Motion-Matching, MIT, copyright 2021 Daniel Holden). Other than there: actions may be
//! loops; past the end of one that is not, the way goes on as it last did, so that a walk that was cut off is no stop; the
//! offsets of jumps are not added up into one, but follow from the list of the last jumps, so that a saved game is small
//! and goes on to the bit; and an action plays a little faster or slower to keep up with the character.

use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::LN_2;
use std::sync::Arc;

use bevy::gltf::gltf::animation::{Interpolation, Property};
use bevy::math::Affine3A;
use bevy::prelude::*;
use locus_protocol::Id;
use serde::Deserialize;

use super::posing::other_side;
use super::{Clip, PROPERTIES, Root, Track, put, share};
use crate::cameras::place;
use crate::character::{self, Character, Stance, Steer, angle};
use crate::data_file;
use crate::graph::{AnimationGraph, Graph};
use crate::instance::{self, FileNode, Templates};
use crate::{TICK_HZ, model};

const TICK: f64 = 1.0 / TICK_HZ;
const STEP: f32 = TICK as f32;
/// How far ahead the way is compared, in ticks.
const AHEAD: [usize; 3] = [20, 40, 60];
/// No jump goes so near to the end of an action that does not loop, or to where it already is. In ticks.
const NEAR: usize = 20;
/// Of moments that share a box, as in the original.
const BOXES: [usize; 2] = [64, 16];
/// A foot that is slower than this over the ground, in metres a second, is down.
const STILL: f32 = 0.3;

/// In a graph's file, what a state has in place of `actions`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Matching {
    pub actions: Vec<String>,
    /// Those of them that begin again at their end.
    pub loops: Vec<String>,
    /// Also takes all of them as seen in a mirror, by the names of the bones.
    pub mirrored: bool,
    /// Bones that stand on the ground.
    pub feet: Vec<String>,
    pub hip: String,
    pub weights: Weights,
    /// Ticks from one search to the next.
    pub search_every: u32,
    /// Seconds until half of what a jump changed is gone.
    pub blend: f32,
    pub goes: Goes,
    /// Seconds until the character has half of the velocity, and is half turned to where it is to go.
    pub velocity_halflife: f32,
    pub turn_halflife: f32,
    /// How much faster or slower than made an action plays at most, to keep up with the character.
    pub stretch: f32,
    /// How far the mesh may be from the character, in metres and in degrees, with `Held`.
    pub leash: f32,
    pub leash_angle: f32,
}

impl Default for Matching {
    fn default() -> Self {
        Self {
            actions: Vec::new(),
            loops: Vec::new(),
            mirrored: false,
            feet: ["DEF-foot.L", "DEF-foot.R"].map(str::to_owned).into(),
            hip: "DEF-spine".into(),
            weights: Weights::default(),
            search_every: 10,
            blend: 0.1,
            goes: Goes::default(),
            velocity_halflife: 0.27,
            turn_halflife: 0.27,
            stretch: 0.15,
            leash: 0.15,
            leash_angle: 45.0,
        }
    }
}

/// How much each kind of likeness counts.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Weights {
    pub foot_places: f32,
    pub foot_speeds: f32,
    pub hip_speed: f32,
    pub places: f32,
    pub facings: f32,
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            foot_places: 0.75,
            foot_speeds: 1.0,
            hip_speed: 1.0,
            places: 1.0,
            facings: 1.5,
        }
    }
}

/// Who moves the character.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
pub enum Goes {
    /// Its `Steer`, softly, and the mesh goes the way of the actions, held near to it.
    #[default]
    Held,
    /// Its `Steer`, softly, and the mesh stays on it.
    Steered,
    /// The actions, as root motion does.
    Animated,
}

impl Matching {
    pub fn check(&self) -> Result<(), &'static str> {
        let Weights {
            foot_places,
            foot_speeds,
            hip_speed,
            places,
            facings,
        } = self.weights;
        let sizes = [
            foot_places,
            foot_speeds,
            hip_speed,
            places,
            facings,
            self.leash,
            self.leash_angle,
        ];
        let halves = [self.blend, self.velocity_halflife, self.turn_halflife];
        let rows = [
            (!self.actions.is_empty(), "matching takes actions"),
            (
                (self.loops.iter()).all(|action| self.actions.contains(action)),
                "the loops of matching are some of its actions",
            ),
            (!self.feet.is_empty(), "matching takes the bones of feet"),
            (self.search_every > 0, "search_every is 1 tick or more"),
            (
                sizes.iter().all(|size| *size >= 0.0),
                "weights and leashes are 0 or more",
            ),
            (
                halves.iter().all(|half| *half > 0.0),
                "blend and the halflives are more than 0 seconds",
            ),
            (
                (0.0..1.0).contains(&self.stretch),
                "stretch is from 0 up to, not including, 1",
            ),
        ];
        let wrong = rows.iter().find(|(is_right, _)| !is_right);
        wrong.map_or(Ok(()), |(_, why)| Err(*why))
    }

    pub fn bones(&self) -> impl Iterator<Item = &String> {
        self.feet.iter().chain([&self.hip])
    }
}

/// What motion matching is at in a state.
#[derive(Reflect, Clone, Debug, Default)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Matched {
    pub now: Moment,
    /// How often it went elsewhere since the state began.
    pub jumps: u32,
    /// Which feet the action has on the ground. `Feet` holds them there.
    pub down: BTreeMap<String, bool>,
    /// How far the mesh is from the entity, along its axes, and turned to the left, in radians.
    pub away: Vec3,
    pub away_turn: f32,
    /// Ticks until the next search.
    pub wait: u32,
    /// Where the character was to go in the last tick, in metres a second along the axes of the world.
    pub wish: Vec3,
    /// Of what moves the character, along the axes of the world, and how fast it turns, in radians a second.
    pub acceleration: Vec3,
    pub turn: f32,
    /// The last jumps, the newest last, for as long as they are seen.
    pub past: Vec<Jump>,
}

#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Moment {
    pub action: String,
    pub mirrored: bool,
    pub seconds: f32,
}

#[derive(Reflect, Clone, Debug, Default)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct Jump {
    pub from: Moment,
    pub to: Moment,
    pub ticks: u32,
}

/// A place on the ground and a turn to the left, as something else sees them.
#[derive(Clone, Copy, Debug, Default)]
struct Way {
    at: Vec3,
    turn: f32,
}

impl Way {
    fn turned(&self) -> Quat {
        Quat::from_rotation_y(self.turn)
    }

    /// Where one is that this one sees at `next`.
    fn then(self, next: Self) -> Self {
        Self {
            at: self.at + self.turned() * next.at,
            turn: self.turn + next.turn,
        }
    }

    /// Where this one sees another.
    fn sees(self, other: Self) -> Self {
        Self {
            at: self.turned().inverse() * (other.at - self.at),
            turn: other.turn - self.turn,
        }
    }

    fn times(self, much: f32) -> Self {
        Self {
            at: self.at * much,
            turn: self.turn * much,
        }
    }

    fn plus(self, other: Self) -> Self {
        Self {
            at: self.at + other.at,
            turn: self.turn + other.turn,
        }
    }

    fn affine(self) -> Affine3A {
        Affine3A::from_rotation_translation(self.turned(), self.at)
    }
}

/// A critically damped spring, by how fast it is, as spring.h has it.
#[derive(Clone, Copy)]
struct Spring(f32);

impl Spring {
    fn of(halflife: f32) -> Self {
        Self(2.0 * LN_2 / halflife)
    }

    /// How much is left of an offset after some time, and how far one gets that begins with a speed of 1.
    fn decay(self, seconds: f32) -> [f32; 2] {
        let left = (-self.0 * seconds).exp();
        [left * (1.0 + self.0 * seconds), left * seconds]
    }

    /// The value and its speed after some time on the way to a goal.
    fn follow(self, value: Vec3, speed: Vec3, goal: Vec3, seconds: f32) -> (Vec3, Vec3) {
        let left = (-self.0 * seconds).exp();
        let off = value - goal;
        let push = speed + off * self.0;
        (
            goal + (off + push * seconds) * left,
            (speed - push * self.0 * seconds) * left,
        )
    }

    /// How far one gets whose velocity goes to a goal.
    fn way(self, velocity: Vec3, acceleration: Vec3, goal: Vec3, seconds: f32) -> Vec3 {
        let y = self.0;
        let left = (-y * seconds).exp();
        let off = velocity - goal;
        let push = acceleration + off * y;
        goal * seconds + (off + push / y) / y - (off + push * seconds + push / y) * left / y
    }
}

/// An action that is searched, as it is or in a mirror.
struct Take {
    clip: Arc<Clip>,
    mirrored: bool,
    looped: bool,
    /// Where its moments begin among all.
    start: usize,
    /// From one moment to the next, in seconds: a tick, or so near to it that a loop has a whole number of them.
    tick: f64,
    /// Where the character is at each moment. A loop has one more, for its end.
    ways: Vec<Way>,
    /// For each moment, by foot.
    down: Vec<Vec<bool>>,
}

impl Take {
    fn count(&self) -> usize {
        self.down.len()
    }

    /// Before its beginning and after its end it goes on as it does there.
    fn way(&self, moment: isize) -> Way {
        /// Over so many moments, as one alone says little.
        const PACE: usize = 10;
        let (ways, last) = (&self.ways, self.ways.len() - 1);
        if self.looped {
            let round = ways[last].then(ways[0].sees(Way::default()));
            let rounds = moment.div_euclid(last as isize);
            let within = ways[moment.rem_euclid(last as isize) as usize];
            let back = Way::default();
            let round = if rounds < 0 { round.sees(back) } else { round };
            return (0..rounds.unsigned_abs()).fold(within, |way, _| round.then(way));
        }
        let near = PACE.min(last);
        let (from, to, more) = match moment {
            before if before < 0 => (0, near, before),
            after if after as usize > last => (last - near, last, after - last as isize),
            within => return ways[within as usize],
        };
        let pace = ways[from].sees(ways[to]).times(1.0 / near.max(1) as f32);
        let (edge, pace) = match more < 0 {
            true => (ways[from], pace.sees(Way::default())),
            false => (ways[to], pace),
        };
        (0..more.unsigned_abs()).fold(edge, |way, _| way.then(pace))
    }

    fn way_at(&self, seconds: f64) -> Way {
        let moment = seconds / self.tick;
        let before = self.way(moment.floor() as isize);
        let after = self.way(moment.floor() as isize + 1);
        let part = moment.fract() as f32;
        before.plus(after.plus(before.times(-1.0)).times(part))
    }

    fn moment(&self, seconds: f64) -> usize {
        ((seconds / self.tick + 0.01) as usize).min(self.count() - 1)
    }

    fn seconds(&self) -> f64 {
        f64::from(self.clip.about.seconds)
    }

    /// Later or earlier in it, and how often it began again on the way.
    fn later(&self, seconds: f64, by: f64) -> (f64, u32) {
        let to = seconds + by;
        match self.looped {
            true => (
                to.rem_euclid(self.seconds()),
                (to / self.seconds()).max(0.0) as u32,
            ),
            false => (to.clamp(0.0, self.seconds()), 0),
        }
    }
}

/// All moments of a state's actions, and what tells them apart.
pub struct Database {
    takes: Vec<Take>,
    /// The bone whose way over the ground is the character's, where its file has it, and what is above it.
    above: Affine3A,
    rest: Transform,
    /// How many numbers a moment has. Those of the way come last.
    wide: usize,
    /// Of all moments after each other.
    features: Vec<f32>,
    /// What was taken from each number, and what it was multiplied with then.
    scales: Vec<(f32, f32)>,
    /// By the sizes in `BOXES`, the least and the most of each number in every box.
    boxes: [Vec<(f32, f32)>; 2],
    /// Metres a second, over `AHEAD[0]` ticks.
    fastest: f32,
}

/// Those of the way: places and facings.
const OF_WAY: usize = AHEAD.len() * 4;

/// The bones whose places are asked for, those above first.
struct Chain {
    bones: Vec<Bone>,
    at: BTreeMap<Id, usize>,
}

struct Bone {
    above: Option<usize>,
    rest: Transform,
    /// Which tracks move it.
    tracks: Vec<usize>,
}

impl Chain {
    fn places(&self, tracks: &[Arc<Track>], seconds: f32, next: &mut [usize]) -> Vec<Affine3A> {
        let mut places: Vec<Affine3A> = Vec::with_capacity(self.bones.len());
        let mut value = [0.0; 4];
        for bone in &self.bones {
            let mut now = bone.rest;
            for index in &bone.tracks {
                let track = &tracks[*index];
                let value = &mut value[..track.wide];
                track.read(seconds, &mut next[*index], value);
                put(&mut now, track.property, value);
            }
            let above = bone.above.map_or(Affine3A::IDENTITY, |above| places[above]);
            places.push(above * now.compute_affine());
        }
        places
    }
}

type Nodes = BTreeMap<Id, FileNode>;

/// From a node up to the topmost.
fn line(nodes: &Nodes, key: Id) -> impl Iterator<Item = Id> {
    std::iter::successors(Some(key), |key| nodes.get(key)?.above)
}

fn turned_at_rest(nodes: &Nodes, key: Option<Id>) -> Quat {
    let line = key.into_iter().flat_map(|key| line(nodes, key));
    line.fold(Quat::IDENTITY, |turned, key| {
        nodes[&key].place.rotation * turned
    })
}

/// A track as seen in a mirror, on the bone of the other side. What is mirrored is how far a bone is turned from its rest, as
/// `posing` does it, which for a single bone comes down to a turn before and one after.
fn mirrored(nodes: &Nodes, track: &Track) -> Track {
    let from = &nodes[&track.node];
    let other = model::key(&other_side(&from.name));
    let node = if nodes.contains_key(&other) {
        other
    } else {
        track.node
    };
    let to = &nodes[&node];
    let flip = |turn: Quat| quat(turn.x, -turn.y, -turn.z, turn.w);
    let above = [to.above, from.above].map(|above| turned_at_rest(nodes, above));
    let before = above[0].inverse() * flip(above[1]);
    let after =
        flip(turned_at_rest(nodes, Some(track.node))).inverse() * turned_at_rest(nodes, Some(node));
    let values = match track.property {
        Property::Rotation => (track.values.chunks(4))
            .flat_map(|turn| (before * flip(Quat::from_slice(turn)) * after).to_array())
            .collect(),
        Property::Translation => {
            let rows = track.values.chunks(3).enumerate();
            let moved = rows.flat_map(|(row, place)| {
                // The tangents of a spline are ways and not places.
                let is_place = track.form != Interpolation::CubicSpline || row % 3 == 1;
                let [was, is] = match is_place {
                    true => [from.place.translation, to.place.translation],
                    false => [Vec3::ZERO; 2],
                };
                let moved = above[1] * (Vec3::from_slice(place) - was) * vec3(-1.0, 1.0, 1.0);
                (is + above[0].inverse() * moved).to_array()
            });
            moved.collect()
        }
        Property::Scale | Property::MorphTargetWeights => track.values.clone(),
    };
    Track {
        node,
        property: track.property,
        form: track.form,
        times: track.times.clone(),
        values,
        wide: track.wide,
    }
}

/// A track that leaves a node as its file has it. The shapes of a mesh are all off in it.
fn still(place: &Transform, node: Id, property: Property, wide: usize) -> Track {
    let values = match property {
        Property::Translation => place.translation.to_array().to_vec(),
        Property::Rotation => place.rotation.to_array().to_vec(),
        Property::Scale => place.scale.to_array().to_vec(),
        Property::MorphTargetWeights => vec![0.0; wide],
    };
    Track {
        node,
        property,
        form: Interpolation::Step,
        times: vec![0.0],
        values,
        wide,
    }
}

/// A take before all are known.
struct Draft {
    take: Take,
    name: String,
    tracks: Vec<Arc<Track>>,
    seconds: f32,
    /// Of the feet and the hip at each moment, as the way of that moment sees them.
    numbers: Vec<f32>,
}

impl Database {
    /// None if the model has none of the actions, or not the bones.
    fn new(matching: &Matching, clips: &[Arc<Clip>], nodes: &Nodes) -> Option<Self> {
        let known = |name: &String| clips.iter().find(|clip| clip.about.name == *name);
        let clips: Vec<&Arc<Clip>> = matching.actions.iter().filter_map(known).collect();
        let bones: Vec<Id> = matching.bones().map(|bone| model::key(bone)).collect();
        if clips.is_empty() || bones.iter().any(|bone| !nodes.contains_key(bone)) {
            return None;
        }
        let hip = *bones.last()?;
        let tops = clips.iter().filter_map(|clip| clip.root);
        let top = tops.min_by_key(|top| line(nodes, *top).count())?;

        // Every take moves the same: from one to the next each property goes over into the same one.
        let mirrors: &[bool] = if matching.mirrored {
            &[false, true]
        } else {
            &[false]
        };
        type Tracks = BTreeMap<super::Part, Arc<Track>>;
        let mut own: Vec<(&Arc<Clip>, bool, Tracks)> = Vec::new();
        for clip in &clips {
            for is_mirrored in mirrors {
                let tracks = clip.tracks.iter().map(|track| match is_mirrored {
                    true => Arc::new(mirrored(nodes, track)),
                    false => track.clone(),
                });
                let tracks = tracks.map(|track| (super::part(track.node, track.property), track));
                own.push((clip, *is_mirrored, tracks.collect()));
            }
        }
        let mut parts: BTreeMap<super::Part, usize> = (own.iter())
            .flat_map(|(.., tracks)| tracks.iter().map(|(part, track)| (*part, track.wide)))
            .collect();
        for bone in [top, hip] {
            parts.insert(super::part(bone, Property::Translation), 3);
            parts.insert(super::part(bone, Property::Rotation), 4);
        }
        let rests: BTreeMap<super::Part, Arc<Track>> = (parts.iter())
            .map(|((node, property), wide)| {
                let rest = still(&nodes[node].place, *node, PROPERTIES[*property], *wide);
                ((*node, *property), Arc::new(rest))
            })
            .collect();

        let mut chain = Chain {
            bones: Vec::new(),
            at: BTreeMap::new(),
        };
        for bone in bones.iter().chain([&top]) {
            let mut line: Vec<Id> = line(nodes, *bone).collect();
            line.reverse();
            for key in line {
                if chain.at.contains_key(&key) {
                    continue;
                }
                let moves = |(index, (node, property)): (usize, &super::Part)| {
                    let is_place = PROPERTIES[*property] != Property::MorphTargetWeights;
                    (*node == key && is_place).then_some(index)
                };
                let above = nodes[&key].above.map(|above| chain.at[&above]);
                chain.at.insert(key, chain.bones.len());
                chain.bones.push(Bone {
                    above,
                    rest: nodes[&key].place,
                    tracks: parts.keys().enumerate().filter_map(moves).collect(),
                });
            }
        }

        let mut drafts: Vec<Draft> = (own.into_iter())
            .map(|(clip, mirrored, mut tracks)| {
                let seconds = clip.about.seconds;
                let looped = matching.loops.contains(&clip.about.name) && seconds > 0.0;
                let ticks = f64::from(seconds) / TICK;
                let tick = match looped {
                    true => f64::from(seconds) / ticks.round().max(1.0),
                    false => TICK,
                };
                let tracks: Vec<Arc<Track>> = (rests.iter())
                    .map(|(part, rest)| tracks.remove(part).unwrap_or_else(|| rest.clone()))
                    .collect();
                Draft {
                    take: Take {
                        clip: (*clip).clone(),
                        mirrored,
                        looped,
                        start: 0,
                        tick,
                        ways: Vec::new(),
                        down: Vec::new(),
                    },
                    name: clip.about.name.clone(),
                    tracks,
                    seconds,
                    numbers: Vec::new(),
                }
            })
            .collect();
        // Many rigs have a bone on the ground that captured actions leave where it is.
        let gets = |bone: Id| {
            let far = drafts.iter().map(|draft| {
                let mut next = vec![0; draft.tracks.len()];
                let mut at = |part: f32| {
                    let places = chain.places(&draft.tracks, part * draft.seconds, &mut next);
                    Vec3::from(places[chain.at[&bone]].translation).with_y(0.0)
                };
                let from = at(0.0);
                [0.25, 0.5, 0.75, 1.0]
                    .map(|part| at(part).distance(from))
                    .into_iter()
                    .fold(0.0, f32::max)
            });
            far.fold(0.0, f32::max)
        };
        let root = match gets(top) < 0.1 && gets(hip) > 0.5 {
            true => hip,
            false => top,
        };
        share(&mut drafts, |draft| {
            draft.measure(&chain, nodes, &bones, root, root == hip);
        });

        let per_foot = matching.feet.len();
        let wide = per_foot * 6 + 3 + OF_WAY;
        let mut features = Vec::new();
        let mut takes = Vec::new();
        for draft in drafts {
            let Draft {
                mut take,
                name,
                tracks,
                seconds,
                numbers,
            } = draft;
            take.start = features.len() / wide;
            let of_root = |(_, track): &(usize, &Arc<Track>)| track.node == root;
            let events = take.clip.events.iter().map(|event| super::Event {
                name: match take.mirrored {
                    true => other_side(&event.name),
                    false => event.name.clone(),
                },
                seconds: event.seconds,
            });
            let clip = Clip {
                about: super::About { name, seconds },
                events: events.collect(),
                root: Some(root),
                root_tracks: (tracks.iter().enumerate())
                    .filter(of_root)
                    .map(|(index, _)| index)
                    .collect(),
                tracks,
            };
            take.clip = Arc::new(clip);
            for (moment, pose) in numbers.chunks(wide - OF_WAY).enumerate() {
                features.extend_from_slice(pose);
                let ahead = AHEAD.map(|ticks| {
                    let to = take.way((moment + ticks) as isize);
                    take.way(moment as isize).sees(to)
                });
                features.extend(way_numbers(ahead));
            }
            takes.push(take);
        }
        let Weights {
            foot_places,
            foot_speeds,
            hip_speed,
            places,
            facings,
        } = matching.weights;
        let feet = std::iter::repeat_n(3, per_foot);
        let kinds = (feet.clone().map(|wide| (wide, foot_places)))
            .chain(feet.map(|wide| (wide, foot_speeds)))
            .chain([(3, hip_speed), (OF_WAY / 2, places), (OF_WAY / 2, facings)]);
        let scales = normalise(&mut features, wide, kinds);
        let boxes = BOXES.map(|size| {
            let boxes = features.chunks(size * wide).flat_map(|moments| {
                let numbers = (0..wide).map(move |at| moments[at..].iter().step_by(wide).copied());
                numbers.map(|numbers| {
                    numbers.fold((f32::MAX, f32::MIN), |(least, most), number| {
                        (least.min(number), most.max(number))
                    })
                })
            });
            boxes.collect()
        });
        let paces = takes.iter().flat_map(|take| {
            let far = AHEAD[0] as isize;
            let way = move |moment| take.way(moment).sees(take.way(moment + far)).at.length();
            (0..take.count() as isize).map(way)
        });
        let above = nodes[&root].above.map_or(Affine3A::IDENTITY, |above| {
            let line = line(nodes, above);
            line.fold(Affine3A::IDENTITY, |below, key| {
                nodes[&key].place.compute_affine() * below
            })
        });
        Some(Self {
            fastest: paces.fold(0.0, f32::max) / (AHEAD[0] as f32 * STEP),
            takes,
            above,
            rest: nodes[&root].place,
            wide,
            features,
            scales,
            boxes,
        })
    }

    fn take(&self, moment: &Moment) -> Option<&Take> {
        self.takes
            .iter()
            .find(|take| take.clip.about.name == moment.action && take.mirrored == moment.mirrored)
    }

    pub fn clip(&self, moment: &Moment) -> Option<&Arc<Clip>> {
        Some(&self.take(moment)?.clip)
    }

    /// The moment nearest to what is asked for, told from its numbers from `first` on. `now` is where it is, which
    /// stays unless another is nearer.
    fn search(&self, asked: &[f32], first: usize, now: Option<usize>) -> Option<usize> {
        let far = |numbers: &mut dyn Iterator<Item = f32>, most: f32| {
            let mut sum = 0.0;
            for number in numbers {
                sum += number * number;
                if sum >= most {
                    return None;
                }
            }
            Some(sum)
        };
        let to_moment = |moment: usize, most: f32| {
            let numbers = &self.features[moment * self.wide..][..self.wide];
            let numbers = numbers[first..].iter().zip(&asked[first..]);
            far(&mut numbers.map(|(is, asked)| asked - is), most)
        };
        let to_box = |size: usize, moment: usize, most: f32| {
            let numbers = &self.boxes[size][moment / BOXES[size] * self.wide..][..self.wide];
            let numbers = numbers[first..].iter().zip(&asked[first..]);
            let outside =
                |((least, most), asked): (&(f32, f32), &f32)| asked - asked.clamp(*least, *most);
            far(&mut numbers.map(outside), most)
        };
        let mut best = now;
        let mut cost = now
            .and_then(|now| to_moment(now, f32::MAX))
            .unwrap_or(f32::MAX);
        for take in &self.takes {
            let count = take.count();
            // Of a short one at least the first half.
            let end = match take.looped {
                true => count,
                false => count - NEAR.min(count / 2),
            };
            let near = |moment: usize| {
                let away = now.map_or(usize::MAX, |now| now.abs_diff(moment));
                let is_here =
                    now.is_some_and(|now| (take.start..take.start + count).contains(&now));
                is_here && (away < NEAR || take.looped && count - away < NEAR)
            };
            let mut moment = take.start;
            while moment < take.start + end {
                let is_far = |size: &usize| to_box(*size, moment, cost).is_none();
                if let Some(size) = (0..BOXES.len()).find(is_far) {
                    moment = (moment / BOXES[size] + 1) * BOXES[size];
                    continue;
                }
                // The boxes are asked once for each of the small ones.
                let next = (moment / BOXES[1] + 1) * BOXES[1];
                for moment in moment..next.min(take.start + end) {
                    if near(moment) {
                        continue;
                    }
                    if let Some(less) = to_moment(moment, cost) {
                        (best, cost) = (Some(moment), less);
                    }
                }
                moment = next;
            }
        }
        best
    }

    /// The moment with this number.
    fn told(&self, moment: usize) -> Moment {
        let after = self.takes.partition_point(|take| take.start <= moment);
        let take = &self.takes[after - 1];
        Moment {
            action: take.clip.about.name.clone(),
            mirrored: take.mirrored,
            seconds: ((moment - take.start) as f64 * take.tick) as f32,
        }
    }

    /// Where the root bone is, as the character's way sees it.
    fn planted(&self, take: &Take, seconds: f64) -> Transform {
        let root = Root {
            clip: &take.clip,
            above: self.above,
            rest: self.rest,
        };
        let place = take.way_at(seconds).affine().inverse() * root.place(seconds as f32);
        Transform::from_matrix(place.into())
    }
}

/// Of ways ahead: where they lead, and then which way one looks there.
fn way_numbers(ahead: [Way; AHEAD.len()]) -> impl Iterator<Item = f32> {
    let places = ahead.map(|way| way.at);
    let facings = ahead.map(|way| way.turned() * Vec3::NEG_Z);
    let all = places.into_iter().chain(facings);
    all.flat_map(|place| [place.x, place.z])
}

/// Has the numbers of a kind go about 0, as far together as its weight says. `kinds` are how many numbers each has, and its
/// weight. Gives what was taken from each number and what it was multiplied with.
fn normalise(
    features: &mut [f32],
    wide: usize,
    kinds: impl Iterator<Item = (usize, f32)>,
) -> Vec<(f32, f32)> {
    let count = (features.len() / wide) as f64;
    let mut scales = Vec::new();
    for (numbers, weight) in kinds {
        let own = scales.len()..scales.len() + numbers;
        let of = |at: usize| features[at..].iter().step_by(wide).copied().map(f64::from);
        let means: Vec<f64> = own.clone().map(|at| of(at).sum::<f64>() / count).collect();
        let spread = own.zip(&means).map(|(at, mean)| {
            let square: f64 = of(at).map(|number| (number - mean).powi(2)).sum();
            (square / count).sqrt()
        });
        let spread = spread.sum::<f64>() / numbers as f64;
        // Nothing tells what is always the same apart.
        let much = if spread > 1e-6 {
            f64::from(weight) / spread
        } else {
            0.0
        };
        scales.extend(means.iter().map(|mean| (*mean as f32, much as f32)));
    }
    for moment in features.chunks_mut(wide) {
        for (number, (mean, much)) in moment.iter_mut().zip(&scales) {
            *number = (*number - mean) * much;
        }
    }
    scales
}

impl Draft {
    /// Works out where the character is at each moment, and its feet and hip. The way of a hip is smoothed, as it sways.
    fn measure(&mut self, chain: &Chain, nodes: &Nodes, bones: &[Id], root: Id, sways: bool) {
        /// So many moments to each side, for places and for turns.
        const SMOOTH: [isize; 2] = [15, 30];
        let Self {
            take,
            tracks,
            numbers,
            seconds,
            ..
        } = self;
        let long = *seconds;
        let ticks = f64::from(long) / take.tick;
        let count = match take.looped {
            true => ticks.round() as usize,
            false => (ticks + 1e-6) as usize + 1,
        };
        let mut next = vec![0; tracks.len()];
        // The last of a loop is its end, where it is as far as it gets.
        let all: Vec<Vec<Affine3A>> = (0..count + usize::from(take.looped))
            .map(|moment| {
                let seconds = (moment as f64 * take.tick) as f32;
                chain.places(tracks, seconds.min(long), &mut next)
            })
            .collect();
        let rest = turned_at_rest(nodes, Some(root));
        let mut before = 0.0;
        let ways = all.iter().map(|places| {
            let (_, turned, at) = places[chain.at[&root]].to_scale_rotation_translation();
            let turned = turned * rest.inverse();
            before += angle(2.0 * turned.y.atan2(turned.w) - before);
            Way {
                at: at.with_y(0.0),
                turn: before,
            }
        });
        take.ways = ways.collect();
        // As many as there are moments, for the ways beyond the ends.
        take.down = vec![Vec::new(); count];
        if sways {
            let mean = |moment: usize, wide: isize| {
                let near = (-wide..=wide).map(|by| {
                    let much = (wide + 1 - by.abs()) as f32 / ((wide + 1) * (wide + 1)) as f32;
                    take.way(moment as isize + by).times(much)
                });
                near.fold(Way::default(), Way::plus)
            };
            let smooth = (0..take.ways.len()).map(|moment| {
                let [at, turn] = SMOOTH.map(|wide| mean(moment, wide));
                Way {
                    at: at.at,
                    turn: turn.turn,
                }
            });
            take.ways = smooth.collect();
        }

        let spot = |moment: usize, bone: &Id| Vec3::from(all[moment][chain.at[bone]].translation);
        // From the moment before to the one after, of those there are.
        let speed = |moment: usize, bone: &Id| {
            let (from, to) = (moment.saturating_sub(1), (moment + 1).min(all.len() - 1));
            (spot(to, bone) - spot(from, bone)) / ((to - from).max(1) as f32 * STEP)
        };
        let feet = &bones[..bones.len() - 1];
        for moment in 0..count {
            let way = take.ways[moment];
            let places = feet.iter().map(|foot| spot(moment, foot) - way.at);
            let speeds = bones.iter().map(|bone| speed(moment, bone));
            let seen = places.chain(speeds).map(|of| way.turned().inverse() * of);
            numbers.extend(seen.flat_map(|of| of.to_array()));
            // Most of the moments around it decide, so that a foot doesn't come loose for single ones.
            let near = moment.saturating_sub(3)..(moment + 4).min(count);
            let is_down = |foot: &Id| {
                let slow = near
                    .clone()
                    .filter(|near| speed(*near, foot).length() < STILL);
                slow.count() * 2 > near.len()
            };
            take.down[moment] = feet.iter().map(is_down).collect();
        }
    }
}

/// How two moments between which it jumped differ, for each track how far off it was and how fast it went off. A rotation is
/// told by an axis as long as its angle.
pub struct Shift {
    tracks: Vec<Option<[Vec3; 2]>>,
    /// Of the root bone as the character's way sees it, its place and its turn.
    root: [[Vec3; 2]; 2],
    /// How much faster it got on.
    way: Way,
}

/// The shortest turn that leads from one to the other.
fn turn_between(from: Quat, to: Quat) -> Vec3 {
    let turn = to * from.inverse();
    let turn = if turn.w < 0.0 { -turn } else { turn };
    turn.normalize().to_scaled_axis()
}

impl Shift {
    fn new(database: &Database, Jump { from, to, .. }: &Jump) -> Option<Self> {
        let (old, new) = (database.take(from)?, database.take(to)?);
        // Up to the moment that it left, and from the one that it went to.
        let [left, came] = [from, to].map(|moment| f64::from(moment.seconds));
        let [before, after] = [old.later(left, -TICK).0, new.later(came, TICK).0];
        let moments = [(old, before), (old, left), (new, came), (new, after)];
        let places = |[a, b, c, d]: [Vec3; 4]| [b - c, ((b - a) - (d - c)) / STEP];
        let turns = |[a, b, c, d]: [Quat; 4]| {
            let speed = turn_between(a, b) - turn_between(c, d);
            [turn_between(c, b), speed / STEP]
        };
        let track = |index: usize| {
            let values = moments.map(|(take, seconds)| {
                let track = &take.clip.tracks[index];
                let mut value = [0.0; 4];
                if track.wide <= 4 {
                    track.read(seconds as f32, &mut 0, &mut value[..track.wide]);
                }
                value
            });
            let shift = match old.clip.tracks[index].property {
                Property::Rotation => {
                    turns(values.map(|value| Quat::from_array(value).normalize()))
                }
                Property::Translation | Property::Scale => {
                    places(values.map(|value| Vec3::from_slice(&value)))
                }
                // Shapes change at once.
                Property::MorphTargetWeights => return None,
            };
            let is_seen = shift.iter().any(|part| part.length_squared() > 1e-12);
            is_seen.then_some(shift)
        };
        let root = moments.map(|(take, seconds)| database.planted(take, seconds));
        let pace = |take: &Take, seconds: f64, by: f64| {
            let way = take.way_at(seconds).sees(take.way_at(seconds + by));
            way.times((1.0 / by) as f32)
        };
        let (was, is) = (pace(old, left, -TICK), pace(new, came, TICK));
        Some(Self {
            tracks: (0..old.clip.tracks.len()).map(track).collect(),
            root: [
                places(root.map(|place| place.translation)),
                turns(root.map(|place| place.rotation)),
            ],
            way: was.plus(is.times(-1.0)),
        })
    }
}

/// What is left of a jump: how it was, and by how much its two parts count.
pub struct Fading {
    shift: Arc<Shift>,
    much: [f32; 2],
}

impl Fading {
    fn left(&self, [off, speed]: [Vec3; 2]) -> Vec3 {
        off * self.much[0] + speed * self.much[1]
    }

    /// Changes the value of a track. Of several the newest comes first.
    pub fn change(&self, track: usize, property: Property, value: &mut [f32]) {
        let Some(shift) = self.shift.tracks[track] else {
            return;
        };
        let left = self.left(shift);
        if property == Property::Rotation {
            let turned = Quat::from_scaled_axis(left) * Quat::from_slice(value);
            return value.copy_from_slice(&turned.to_array());
        }
        for (value, left) in value.iter_mut().zip(left.to_array()) {
            *value += left;
        }
    }
}

/// What was worked out of the last jumps of a figure. It follows from the files and is not worked out in every tick.
#[derive(Default)]
pub struct Shifts(Vec<(Arc<Database>, Jump, Arc<Shift>)>);

impl Shifts {
    fn get(&mut self, database: &Arc<Database>, jump: &Jump) -> Option<Arc<Shift>> {
        let known = self.0.iter().find(|(of, known, _)| {
            Arc::ptr_eq(of, database) && known.from == jump.from && known.to == jump.to
        });
        if let Some((.., shift)) = known {
            return Some(shift.clone());
        }
        let shift = Arc::new(Shift::new(database, jump)?);
        // More than ever fade at once.
        self.0.truncate(31);
        self.0
            .insert(0, (database.clone(), jump.clone(), shift.clone()));
        Some(shift)
    }
}

/// How the character is that the model is on or below, along the axes of the model's entity.
pub struct Body {
    /// Whether there is one that stands on the ground, and so can be driven.
    drives: bool,
    velocity: Vec3,
    goal: Vec3,
    /// How far it has to turn to the left yet, and how fast it may, in radians.
    left: f32,
    turns: f32,
    /// How the entity is turned in the world.
    turned: Quat,
}

impl Body {
    pub fn of(world: &World, entity: Entity) -> Self {
        let yaw = |entity: Entity| place(world, entity).rotation().to_euler(EulerRot::YXZ).0;
        let turned = Quat::from_rotation_y(yaw(entity));
        let walker = character::above(world, entity);
        let parts = walker.and_then(|walker| {
            let parts = (world.get::<Character>(walker)?, world.get::<Steer>(walker)?);
            Some((walker, parts.0, parts.1, world.get::<Stance>(walker)?))
        });
        let Some((walker, character, steer, stance)) = parts else {
            return Self {
                drives: false,
                velocity: Vec3::ZERO,
                goal: Vec3::ZERO,
                left: 0.0,
                turns: 0.0,
                turned,
            };
        };
        let wish = steer.wish();
        let turns = character.turn_speed.to_radians();
        Self {
            drives: stance.ground.is_some(),
            velocity: turned.inverse() * stance.velocity.with_y(0.0),
            goal: turned.inverse() * wish * character.pace(stance),
            left: match wish != Vec3::ZERO && turns > 0.0 {
                true => angle(f32::atan2(-wish.x, -wish.z) - yaw(walker)),
                false => 0.0,
            },
            turns,
            turned,
        }
    }
}

/// How the entity gets on in a tick, along its axes, and what the action passed.
pub struct Went {
    pub way: Vec3,
    pub turn: f32,
    /// Whether that moves it.
    pub moves: bool,
    /// Which part of the action was over before and after, if it had not jumped, and how often it began again in between.
    pub from: f64,
    pub after: f64,
    pub rounds: u32,
}

impl Matched {
    /// The first moment: what goes best where the character is about to go, whatever the pose is.
    pub fn begin(matching: &Matching, database: &Database, body: &Body) -> Self {
        let goal = database.goal(matching, body);
        let mut new = Self {
            wish: body.turned * goal,
            wait: matching.search_every,
            ..default()
        };
        let ahead = new.ahead(matching, body, body.velocity, Vec3::ZERO, goal, body.left);
        let asked = database.asked(None, ahead);
        let found = database.search(&asked, database.wide - OF_WAY, None);
        new.now = database.told(found.unwrap_or(0));
        new.stand(matching, database);
        new
    }

    /// Where the character will be, as it sees that itself, if it is steered on like this.
    fn ahead(
        &self,
        matching: &Matching,
        body: &Body,
        velocity: Vec3,
        acceleration: Vec3,
        goal: Vec3,
        left: f32,
    ) -> [Way; AHEAD.len()] {
        AHEAD.map(|ticks| {
            let seconds = ticks as f32 * STEP;
            let spring = Spring::of(matching.velocity_halflife);
            let turns = Spring::of(matching.turn_halflife);
            let still = turns.follow(Vec3::X * -left, Vec3::X * self.turn, Vec3::ZERO, seconds);
            Way {
                at: spring.way(velocity, acceleration, goal, seconds),
                turn: if body.turns > 0.0 {
                    left + still.0.x
                } else {
                    0.0
                },
            }
        })
    }

    /// Says which feet are down now.
    fn stand(&mut self, matching: &Matching, database: &Database) {
        if let Some(take) = database.take(&self.now) {
            let down = &take.down[take.moment(self.now.seconds.into())];
            let feet = matching.feet.iter().cloned();
            self.down = feet.zip(down.iter().copied()).collect();
        }
    }

    /// Goes on by a tick. None if its files have changed so that it has to begin anew. One that is fading out no longer
    /// searches.
    pub fn go_on(
        &mut self,
        matching: &Matching,
        database: &Arc<Database>,
        shifts: &mut Shifts,
        body: &Body,
        searches: bool,
    ) -> Option<Went> {
        let take = database.take(&self.now)?;
        let goal = database.goal(matching, body);
        let is_animated = matching.goes == Goes::Animated;
        let mut velocity = body.velocity;
        let mut acceleration = body.turned.inverse() * self.acceleration;
        let mut left = body.left;
        // How the entity goes in this tick.
        let mut goes = Way::default();
        if is_animated {
            acceleration = Vec3::ZERO;
        } else if body.drives {
            let spring = Spring::of(matching.velocity_halflife);
            (velocity, acceleration) = spring.follow(velocity, acceleration, goal, STEP);
            let turns = Spring::of(matching.turn_halflife);
            let speed = Vec3::X * self.turn;
            let turned = turns.follow(Vec3::X * -left, speed, Vec3::ZERO, STEP);
            let turn = left + turned.0.x;
            let most = body.turns * STEP;
            let turn = turn.clamp(-most, most);
            left -= turn;
            self.turn = turned.1.x.clamp(-body.turns, body.turns);
            goes = Way {
                at: velocity * STEP,
                turn,
            };
        } else {
            (acceleration, self.turn) = (Vec3::ZERO, 0.0);
            goes.at = velocity * STEP;
        }
        let away = goes.sees(self.away());
        // From here on as the entity sees it after this tick.
        let back = goes.turned().inverse();
        let [seen, push, aim] = [velocity, acceleration, goal].map(|of| back * of);
        let ahead = self.ahead(matching, body, seen, push, aim, left);

        // As fast as the character is, if it is not much faster or slower.
        let first = AHEAD[0] as isize;
        let from = f64::from(self.now.seconds);
        let here = take.moment(from) as isize;
        let made = take.way(here).sees(take.way(here + first)).at.length();
        let wanted = ahead[0].at.length();
        let rate = match made > 0.1 && wanted > 0.1 {
            true => (wanted / made).clamp(1.0 - matching.stretch, 1.0 + matching.stretch),
            false => 1.0,
        };
        let by = TICK * f64::from(rate);

        let mut way = (take.way_at(from)).sees(take.way_at(from + by));
        if !take.looped && from + by > take.seconds() {
            way = take.way_at(from).sees(take.way_at(take.seconds()));
        }
        let (seconds, rounds) = take.later(from, by);
        self.now.seconds = seconds as f32;

        // What it was faster before the last jumps goes over bit by bit.
        let blend = Spring::of(matching.blend);
        let is_over = |jump: &Jump| jump.ticks as f32 * STEP > 8.0 * matching.blend;
        self.past.retain(|jump| !is_over(jump));
        for jump in &mut self.past {
            let shift = shifts.get(database, jump)?;
            let [was, is] = [jump.ticks, jump.ticks + 1].map(|ticks| {
                let [_, far] = blend.decay(ticks as f32 * STEP);
                far
            });
            way = way.plus(shift.way.times(is - was));
            jump.ticks += 1;
        }
        let away = match matching.goes {
            Goes::Held => hold(matching, away, way),
            Goes::Steered | Goes::Animated => Way::default(),
        };
        (self.away, self.away_turn) = (away.at, away.turn);
        if is_animated {
            // No action turns by just as much as is wanted. The rest is made up as softly.
            way.turn += drawn(left, way.turn, TURNS);
            (goes, self.turn) = (way, way.turn / STEP);
        }

        let is_over = !take.looped && seconds + TICK / 2.0 >= take.seconds();
        let wish = body.turned * goal;
        // A person who changes what they want doesn't wait for the next search.
        let is_new = wish.distance(self.wish) > 0.5;
        self.wish = wish;
        self.acceleration = body.turned * acceleration;
        self.wait = self.wait.saturating_sub(1);
        if searches && (self.wait == 0 || is_over || is_new) {
            self.wait = matching.search_every;
            let now = take.start + take.moment(seconds);
            let asked = database.asked(Some(now), ahead.map(|way| away.sees(way)));
            let found = database.search(&asked, 0, (!is_over).then_some(now));
            if let Some(found) = found.filter(|found| *found != now) {
                let to = database.told(found);
                let from = std::mem::replace(&mut self.now, to.clone());
                self.jumps += 1;
                self.past.push(Jump { from, to, ticks: 0 });
            }
        }
        self.stand(matching, database);
        Some(Went {
            way: goes.at,
            turn: goes.turn,
            moves: is_animated || body.drives,
            from: from / take.seconds().max(TICK),
            after: seconds / take.seconds().max(TICK),
            rounds,
        })
    }

    fn away(&self) -> Way {
        Way {
            at: self.away,
            turn: self.away_turn,
        }
    }

    /// Which part of its action is over, in few digits, so that a saved game gives back the very same.
    pub fn over(&self, database: &Database) -> f64 {
        const DIGITS: f64 = 1e6;
        let take = database.take(&self.now);
        let over = take.map_or(0.0, |take| {
            f64::from(self.now.seconds) / take.seconds().max(TICK)
        });
        (over * DIGITS).round() / DIGITS
    }

    /// What of the last jumps is still seen, the newest first, and where that has the root bone, as the one above it sees it.
    pub fn show(
        &self,
        matching: &Matching,
        database: &Arc<Database>,
        shifts: &mut Shifts,
    ) -> Option<(Vec<Fading>, Transform)> {
        let blend = Spring::of(matching.blend);
        let fading = self.past.iter().rev().filter_map(|jump| {
            Some(Fading {
                shift: shifts.get(database, jump)?,
                much: blend.decay(jump.ticks as f32 * STEP),
            })
        });
        let fading: Vec<Fading> = fading.collect();
        let mut place = database.planted(database.take(&self.now)?, self.now.seconds.into());
        for jump in &fading {
            let [at, turned] = jump.shift.root.map(|shift| jump.left(shift));
            place.translation += at;
            place.rotation = Quat::from_scaled_axis(turned) * place.rotation;
        }
        let place = database.above.inverse() * self.away().affine() * place.compute_affine();
        Some((fading, Transform::from_matrix(place.into())))
    }
}

/// How something is drawn to where it should be: seconds until half is made up, and the least that it gets on in a second, in
/// metres or in radians.
const PLACES: [f32; 2] = [0.1, 0.05];
const TURNS: [f32; 2] = [0.2, 0.3];

/// What is made up in a tick of what is left, by at most half of how far it goes by itself, as in the original, or a little
/// when it stands.
fn drawn(left: f32, goes: f32, [half, least]: [f32; 2]) -> f32 {
    let most = (goes.abs() / 2.0).max(least * STEP);
    (left * (1.0 - (-LN_2 * STEP / half).exp())).clamp(-most, most)
}

/// The mesh goes the way of its action, and is drawn to the character, so slowly that it hardly shows, and never let off the
/// leash.
fn hold(matching: &Matching, away: Way, way: Way) -> Way {
    let mut away = away.then(way);
    away.turn = angle(away.turn);
    let far = away.at.length();
    away.at -= away.at.normalize_or_zero() * drawn(far, way.at.length(), PLACES);
    away.turn -= drawn(away.turn, way.turn, TURNS);
    let leash = matching.leash_angle.to_radians();
    Way {
        at: away.at.clamp_length_max(matching.leash),
        turn: away.turn.clamp(-leash, leash),
    }
}

impl Database {
    /// Where the character is to go, no faster than the actions can keep up with.
    fn goal(&self, matching: &Matching, body: &Body) -> Vec3 {
        (body.goal).clamp_length_max(self.fastest * (1.0 + matching.stretch))
    }

    /// What is looked for, in the numbers of moments: the pose of one of them, and a way ahead.
    fn asked(&self, now: Option<usize>, ahead: [Way; AHEAD.len()]) -> Vec<f32> {
        let of_pose = self.wide - OF_WAY;
        let mut asked = match now {
            Some(now) => self.features[now * self.wide..][..of_pose].to_vec(),
            None => vec![0.0; of_pose],
        };
        let scales = &self.scales[of_pose..];
        let numbers = way_numbers(ahead).zip(scales);
        asked.extend(numbers.map(|(number, (mean, much))| (number - mean) * much));
        asked
    }
}

/// Those in use, each for a model's file and what a graph says.
#[derive(Resource, Default)]
pub struct Databases(Vec<Kept>);

struct Kept {
    file: String,
    matching: Matching,
    /// Of the version of the file that it was made from.
    clip: Arc<Clip>,
    /// None if the model does not have what it takes.
    database: Option<Arc<Database>>,
}

impl Databases {
    fn position(&self, file: &str, clip: &Arc<Clip>, matching: &Matching) -> Option<usize> {
        self.0.iter().position(|kept| {
            Arc::ptr_eq(&kept.clip, clip) && kept.file == file && kept.matching == *matching
        })
    }
}

pub fn find(world: &World, file: &str, matching: &Matching) -> Option<Arc<Database>> {
    let clip = world.resource::<Templates>().clips(file)?.first()?;
    let databases = world.resource::<Databases>();
    let kept = databases.position(file, clip, matching)?;
    databases.0[kept].database.clone()
}

/// Makes those that the scene takes and that are not there yet: as soon as a model and its graph are, be it while the scene is
/// edited, so that no game waits for it. Two minutes of actions, also in the mirror, take some 0.2 seconds.
pub fn prepare(world: &mut World) {
    let mut users = world.query::<(Entity, &AnimationGraph)>();
    let mut wanted: Vec<(String, Arc<Graph>)> = Vec::new();
    let mut seen = BTreeSet::new();
    for (entity, graph) in users.iter(world) {
        let Some(file) = instance::file_at(world, entity) else {
            continue;
        };
        if seen.insert((file.clone(), &graph.file))
            && let Ok(graph) = data_file::get::<Graph>(world, &graph.file)
        {
            wanted.push((file, graph));
        }
    }
    let states = wanted.iter().flat_map(|(file, graph)| {
        let states = graph.layers.iter().flat_map(|layer| &layer.states);
        states.filter_map(move |state| Some((file, state.matching.as_ref()?)))
    });
    let mut databases = std::mem::take(&mut *world.resource_mut::<Databases>());
    let mut kept: Vec<Kept> = Vec::new();
    for (file, matching) in states {
        // Several states or graphs may say the same.
        if (kept.iter()).any(|kept| kept.file == *file && kept.matching == *matching) {
            continue;
        }
        let templates = world.resource::<Templates>();
        let Some(clips) = templates.clips(file).filter(|clips| !clips.is_empty()) else {
            continue;
        };
        let database = match databases.position(file, &clips[0], matching) {
            Some(known) => databases.0.swap_remove(known).database,
            None => {
                let made = Database::new(matching, clips, &templates.nodes(file));
                if made.is_none() {
                    error!("{file} has not the bones or actions that its graph matches");
                }
                made.map(Arc::new)
            }
        };
        kept.push(Kept {
            file: file.clone(),
            matching: matching.clone(),
            clip: clips[0].clone(),
            database,
        });
    }
    world.insert_resource(Databases(kept));
}
