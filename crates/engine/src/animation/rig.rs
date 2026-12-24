//! What a model that plays keeps from one tick to the next: where in memory each property of its nodes is, and where each
//! track was read last. All of it could be worked out anew from the files and the world, only not for hundreds of bones in
//! every tick.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use bevy::gltf::gltf::animation::Property;
use bevy::math::Affine3A;
use bevy::prelude::*;
use locus_protocol::Id;

use super::{Cast, Clip, PROPERTIES, Part, add, ease, part, put, put_weights, root, take};
use crate::bones::{self, Found};
use crate::model;

#[derive(Component, Default)]
pub struct Rig {
    /// As they were when the slots were made for them.
    nodes: Arc<BTreeMap<Id, Found>>,
    slots: Vec<Slot>,
    /// By the property and how many numbers it has.
    places: HashMap<(Part, usize), usize>,
    clips: Vec<Bound>,
    /// Those of the layers, in their order.
    masks: Vec<Mask>,
    numbers: Numbers,
}

/// Those of all slots after each other.
#[derive(Default)]
struct Numbers {
    /// How the nodes were before, for what comes next may leave some of them alone.
    rest: Vec<f32>,
    posed: Vec<f32>,
    /// Of the layer that is being worked out.
    sum: Vec<f32>,
}

/// A property of a node.
struct Slot {
    part: Part,
    /// Nothing if the game took it away.
    node: Option<Found>,
    /// Where its numbers begin, and how many there are.
    at: usize,
    wide: usize,
    /// How much there is of it in the layer that is being worked out. None: it does not move it.
    much: Option<f32>,
    has_rest: bool,
    is_posed: bool,
    /// Of the first of a node: it was moved once, and is drawn between two ticks.
    is_moved: bool,
    is_eased: bool,
}

/// A clip on the nodes of this model.
struct Bound {
    clip: Arc<Clip>,
    tracks: Vec<Reader>,
}

struct Reader {
    slot: usize,
    /// The key after the time that was read last.
    next: usize,
}

/// What a layer moves.
struct Mask {
    bones: Vec<String>,
    /// By slot.
    moved: Vec<bool>,
}

impl Slot {
    fn numbers(&self) -> Range<usize> {
        self.at..self.at + self.wide
    }
}

impl Rig {
    /// Before each tick, with the nodes of now.
    pub fn follow(&mut self, nodes: Arc<BTreeMap<Id, Found>>) {
        if Arc::ptr_eq(&self.nodes, &nodes) {
            return;
        }
        for slot in &mut self.slots {
            let node = nodes.get(&slot.part.0).copied();
            let is_same = slot.node == node;
            // A bone that was folded, or is now, has moved all the same.
            let was_folded =
                [slot.node, node].map(|node| node.is_some_and(|node| node.whole().is_none()));
            slot.is_moved &= is_same || node.is_some() && was_folded.contains(&true);
            slot.is_eased &= is_same;
            slot.node = node;
        }
        self.masks.clear();
        self.nodes = nodes;
    }

    pub fn nodes(&self) -> &BTreeMap<Id, Found> {
        &self.nodes
    }

    fn slot(&mut self, part: Part, wide: usize) -> usize {
        let numbers = &mut self.numbers;
        *self.places.entry((part, wide)).or_insert_with(|| {
            self.slots.push(Slot {
                part,
                node: self.nodes.get(&part.0).copied(),
                at: numbers.rest.len(),
                wide,
                much: None,
                has_rest: false,
                is_posed: false,
                is_moved: false,
                is_eased: false,
            });
            for all in [&mut numbers.rest, &mut numbers.posed, &mut numbers.sum] {
                all.resize(all.len() + wide, 0.0);
            }
            self.slots.len() - 1
        })
    }

    fn bound(&self, clip: &Arc<Clip>) -> Option<usize> {
        self.clips
            .iter()
            .position(|known| Arc::ptr_eq(&known.clip, clip))
    }

    /// Finds a place for all that a clip moves, once.
    fn bind(&mut self, clip: &Arc<Clip>) {
        if self.bound(clip).is_some() {
            return;
        }
        // Those of a file that has changed since are nobody else's.
        self.clips
            .retain(|bound| Arc::strong_count(&bound.clip) > 1);
        let mut tracks = Vec::new();
        for track in &clip.tracks {
            let slot = self.slot(part(track.node, track.property), track.wide);
            tracks.push(Reader { slot, next: 0 });
        }
        self.clips.push(Bound {
            clip: clip.clone(),
            tracks,
        });
    }

    /// Finds out which slots are of these bones or below them, if they are not known from the last tick.
    fn mask(&mut self, world: &World, layer: usize, bones: &[String]) {
        let known = self.masks.get(layer);
        if known.is_some_and(|mask| mask.bones == bones && mask.moved.len() == self.slots.len()) {
            return;
        }
        let tops: HashSet<Found> = (bones.iter())
            .filter_map(|bone| self.nodes.get(&model::key(bone)).copied())
            .collect();
        let is_moved = |slot: &Slot| {
            let mut line = std::iter::successors(slot.node, |node| node.above(world));
            bones.is_empty() || line.any(|node| tops.contains(&node))
        };
        let mask = Mask {
            bones: bones.to_vec(),
            moved: self.slots.iter().map(is_moved).collect(),
        };
        self.masks.truncate(layer);
        self.masks.push(mask);
    }

    /// Mixes what the layers show. The world only gets it by `show`.
    pub fn mix<'a>(
        &mut self,
        world: &World,
        entity: Entity,
        layers: impl Iterator<Item = (&'a [String], &'a [Cast])> + Clone,
    ) {
        for slot in &mut self.slots {
            slot.is_posed = false;
        }
        // All slots first, as the masks are for all.
        for cast in layers.clone().flat_map(|(_, casts)| casts) {
            self.bind(&cast.clip);
            if let Some(root) = cast.clip.root.filter(|_| cast.planted) {
                self.slot(part(root, Property::Translation), 3);
                self.slot(part(root, Property::Rotation), 4);
            }
        }
        for (layer, (bones, casts)) in layers.enumerate() {
            self.mask(world, layer, bones);
            self.numbers.sum.fill(0.0);
            for cast in casts {
                self.add(world, entity, layer, cast);
            }
            self.lay_over(world);
        }
    }

    fn add(&mut self, world: &World, entity: Entity, layer: usize, cast: &Cast) {
        let planted = (cast.planted)
            .then(|| root(world, entity, &self.nodes, &cast.clip))
            .flatten()
            .map(|root| {
                let place = Affine3A::from(root.way(cast.over)).inverse() * root.at(cast.over);
                let place = Transform::from_matrix((root.above.inverse() * place).into());
                let at = self.places[&(part(root.node, Property::Translation), 3)];
                let turned = self.places[&(part(root.node, Property::Rotation), 4)];
                (at, place.translation, turned, place.rotation)
            });
        let is_planted =
            |slot: usize| planted.is_some_and(|(at, _, turned, _)| slot == at || slot == turned);
        let bound = self.bound(&cast.clip).expect("bound before");
        let Self {
            slots,
            clips,
            masks,
            numbers,
            ..
        } = self;
        let mut add = |slot: usize, value: &[f32]| {
            let slot = &mut slots[slot];
            add(
                &mut numbers.sum[slot.numbers()],
                value,
                cast.weight,
                slot.part.1,
            );
            *slot.much.get_or_insert_default() += cast.weight;
        };
        let seconds = (cast.over * f64::from(cast.clip.about.seconds)) as f32;
        let mut value = Vec::new();
        for (track, reader) in cast.clip.tracks.iter().zip(&mut clips[bound].tracks) {
            if masks[layer].moved[reader.slot] && !is_planted(reader.slot) {
                value.resize(track.wide, 0.0);
                track.read(seconds, &mut reader.next, &mut value);
                add(reader.slot, &value);
            }
        }
        if let Some((at, place, turned, turn)) = planted {
            add(at, &place.to_array());
            add(turned, &turn.to_array());
        }
    }

    /// Lays a layer over those below it, or over how the nodes were.
    fn lay_over(&mut self, world: &World) {
        let Numbers { rest, posed, sum } = &mut self.numbers;
        for slot in &mut self.slots {
            let Some(much) = slot.much.take() else {
                continue;
            };
            let own = slot.numbers();
            if !slot.has_rest {
                let now = (slot.node).and_then(|node| take(world, node, PROPERTIES[slot.part.1]));
                let Some(now) = now.filter(|now| now.len() == slot.wide) else {
                    continue;
                };
                rest[own.clone()].copy_from_slice(&now);
                slot.has_rest = true;
            }
            let below = match slot.is_posed {
                true => &posed[own.clone()],
                false => &rest[own.clone()],
            };
            add(&mut sum[own.clone()], below, 1.0 - much, slot.part.1);
            posed[own.clone()].copy_from_slice(&sum[own]);
            slot.is_posed = true;
        }
    }

    /// Puts the nodes where the pose has them, and those that it leaves alone from now on where they were before.
    pub fn show(
        &mut self,
        world: &mut World,
        entity: Entity,
        places: &mut QueryState<&mut Transform>,
    ) {
        let mut folded = bones::lend(world, entity);
        // The properties of a node stand after each other.
        for slots in (self.slots).chunk_by_mut(|slot, next| slot.node == next.node) {
            let Some(node) = slots[0].node else {
                slots
                    .iter_mut()
                    .for_each(|slot| slot.has_rest &= slot.is_posed);
                continue;
            };
            let now = match node {
                Found::There(node) => places.get(world, node).copied().unwrap_or_default(),
                Found::Folded { at, .. } => folded.now[at],
            };
            let mut place = now;
            for slot in &mut *slots {
                let numbers = match (slot.is_posed, slot.has_rest) {
                    (true, _) => &self.numbers.posed[slot.numbers()],
                    (false, true) => &self.numbers.rest[slot.numbers()],
                    (false, false) => continue,
                };
                slot.has_rest = slot.is_posed;
                put(&mut place, PROPERTIES[slot.part.1], numbers);
                if let (Property::MorphTargetWeights, Some(node)) =
                    (PROPERTIES[slot.part.1], node.whole())
                {
                    put_weights(world, node, numbers);
                }
            }
            if place == now {
                continue;
            }
            // Most bones that a clip names never move in it, and what stands still needs no easing. The first tick puts them
            // into the pose, and that is no way to go.
            let first = &mut slots[0];
            let was_moved = std::mem::replace(&mut first.is_moved, true);
            match node {
                Found::There(node) => {
                    if was_moved && !first.is_eased {
                        ease(world, node);
                        first.is_eased = true;
                    }
                    if let Ok(mut now) = places.get_mut(world, node) {
                        *now = place;
                    }
                }
                Found::Folded { at, .. } => {
                    folded.now[at] = place;
                    if !was_moved {
                        folded.before[at] = place;
                    }
                }
            }
        }
        bones::give_back(world, entity, folded);
    }

    /// Leaves the model as it was before it played.
    pub fn end(mut self, world: &mut World, entity: Entity) {
        for slot in &mut self.slots {
            slot.is_posed = false;
        }
        let mut places = world.query::<&mut Transform>();
        self.show(world, entity, &mut places);
    }
}
