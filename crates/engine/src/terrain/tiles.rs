//! A land of several terrains side by side, for what is too large for one. That they belong together is said by the names of
//! their heights: beside `land_3_-2.png` lies `land_4_-2.png` to the right and `land_3_-1.png` in front.
//!
//! Tiles have the heights at their common border both, and it is one tile's that counts, or a gap would be seen wherever two
//! files differ by a digit: of two beside each other that of the right one, of two behind each other that of the front one.
//! The slopes at a border take what lies one farther from the file beside.

use std::path::Path;

use bevy::prelude::*;
use locus_protocol::{Command, CommandError, Components, Id, Reply};
use rayon::prelude::*;
use serde_json::{Value, json};

use super::brush::raster_of_weights;
use super::field::{self, Field};
use super::files::{Files, Raster};
use super::scatter::Scatter;
use super::{Ground, Lands, Terrain};
use crate::bones;
use crate::edit::{self, Gesture};
use crate::ids::{Ids, SceneId};
use crate::instance::Inner;
use crate::script::Project;
use crate::shape;

/// What a tile takes from: those whose border counts, the corner after the edges, and those that lie behind its own.
pub const BESIDE: [IVec2; 5] = [
    IVec2::new(1, 0),
    IVec2::new(0, 1),
    IVec2::new(1, 1),
    IVec2::new(-1, 0),
    IVec2::new(0, -1),
];

/// The name of a tile's file in parts.
#[derive(PartialEq)]
pub struct Name<'a> {
    pub land: &'a str,
    pub at: IVec2,
    /// Such as ".png".
    pub end: &'a str,
}

impl<'a> Name<'a> {
    pub fn of(file: &'a str) -> Option<Self> {
        let (rest, end) = file.split_at(file.rfind('.')?);
        let (rest, z) = rest.rsplit_once('_')?;
        let (land, x) = rest.rsplit_once('_')?;
        let at = ivec2(x.parse().ok()?, z.parse().ok()?);
        Some(Self { land, at, end })
    }

    pub fn file(&self) -> String {
        let Self { land, at, end } = self;
        format!("{land}_{}_{}{end}", at.x, at.y)
    }

    /// Whether both are of one land.
    pub fn is_beside(&self, other: &Self) -> bool {
        (self.land, self.end) == (other.land, other.end)
    }
}

/// The file of the heights beside those of a tile.
pub fn beside(file: &str, by: IVec2) -> Option<String> {
    let name = Name::of(file)?;
    let at = name.at + by;
    Some(Name { at, ..name }.file())
}

/// What a tile has to know of the one beside it, from 0 to 1.
#[derive(Clone, PartialEq)]
pub struct Strip {
    /// Where that one lies.
    pub by: IVec2,
    /// The heights at the common border, and one farther.
    border: Vec<f32>,
    beyond: Vec<f32>,
}

impl Strip {
    pub fn of(raster: &Raster, by: IVec2) -> Self {
        let last = raster.side - 1;
        let line = |depth: u32| {
            let along = |by: i32, at: u32| match by {
                1 => depth,
                -1 => last - depth,
                _ => at,
            };
            let count = if by.x != 0 && by.y != 0 {
                1
            } else {
                raster.side
            };
            (0..count)
                .map(|at| raster.at(along(by.x, at), along(by.y, at))[0])
                .collect()
        };
        let (border, beyond) = (line(0), line(1));
        Self { by, border, beyond }
    }

    /// Of a tile that nothing has sculpted since the last save; None if it has no file.
    pub fn read(assets: &Path, file: &str, by: IVec2) -> Option<Self> {
        let values = field::read(&assets.join(file)).ok()?;
        let side = values.len().isqrt() as u32;
        let raster = Raster {
            side,
            parts: 1,
            values,
        };
        Some(Self::of(&raster, by))
    }

    /// Whether its tile is as fine as the field.
    fn fits(&self, field: &Field) -> bool {
        let count = if self.by.x != 0 && self.by.y != 0 {
            1
        } else {
            field.cells + 1
        };
        self.border.len() == count as usize
    }

    /// As files have it.
    pub fn round(&mut self) {
        let all = self.border.iter_mut().chain(&mut self.beyond);
        all.for_each(|height| *height = field::as_in_file(*height));
    }

    /// Where along the border another one differs.
    pub fn changes<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = u32> + 'a {
        let both = |strip: &'a Self| strip.border.iter().zip(&strip.beyond);
        (0..)
            .zip(both(self).zip(both(other)))
            .filter(|(_, (now, then))| now != then)
            .map(|(at, _)| at)
    }

    /// The place on the grid of one of its heights at the border.
    pub fn place(&self, field: &Field, at: u32) -> UVec2 {
        let along = |by: i32| match by {
            1 => field.cells,
            -1 => 0,
            _ => at,
        };
        uvec2(along(self.by.x), along(self.by.y))
    }
}

/// Joins a tile to those beside it.
pub fn stitch(field: &mut Field, terrain: &Terrain, strips: &[Strip]) {
    for strip in strips {
        if !strip.fits(field) {
            continue;
        }
        if strip.by.min_element() >= 0 {
            for (at, height) in (0..).zip(&strip.border) {
                let UVec2 { x, y: z } = strip.place(field, at);
                field.set(x, z, std::iter::once(terrain.metres(*height)));
            }
        }
        if let Some(side) = Field::rim(strip.by) {
            let beyond = strip.beyond.iter().map(|height| terrain.metres(*height));
            field.beyond[side] = beyond.collect();
        }
    }
}

/// The terrains of a land that are there. For one that is no tile only itself.
pub fn of_land(world: &mut World, id: Id) -> Vec<(Id, Entity)> {
    let Some(entity) = world.resource::<Ids>().whole(id) else {
        return Vec::new();
    };
    let Some(own) = world.get::<Terrain>(entity).cloned() else {
        return Vec::new();
    };
    let Some(name) = Name::of(&own.heights) else {
        return vec![(id, entity)];
    };
    let mut terrains = world.query::<(&SceneId, Entity, &Terrain)>();
    let mut all: Vec<_> = (terrains.iter(world))
        .filter_map(|(id, entity, terrain)| {
            let is_beside = Name::of(&terrain.heights)?.is_beside(&name);
            (is_beside && terrain.size == own.size).then_some((id.0, entity))
        })
        .collect();
    all.sort_unstable_by_key(|(id, ..)| *id);
    all
}

/// Whether a stroke that began on one goes on over the other.
pub fn are_joined(world: &mut World, one: Id, other: Id) -> bool {
    one == other || (of_land(world, one).iter()).any(|(id, _)| *id == other)
}

/// The part of a raster that a tile has, both borders included, with so many texels to a side.
fn cut(raster: &Raster, tile: UVec2, across: u32, side: u32) -> Raster {
    let last = raster.side - 1;
    let on = |tile: u32, at: u32| {
        let share = f64::from(last) / f64::from((side - 1) * across);
        let at = f64::from(tile * (side - 1) + at) * share;
        (at as u32, at.fract() as f32)
    };
    let values = (0..side * side).flat_map(|index| {
        let (x, right) = on(tile.x, index % side);
        let (z, front) = on(tile.y, index / side);
        (0..raster.parts).map(move |part| {
            let at = |x: u32, z: u32| raster.at(x.min(last), z.min(last))[part];
            let row = |z: u32| at(x, z).lerp(at(x + 1, z), right);
            row(z).lerp(row(z + 1), front)
        })
    });
    Raster {
        side,
        parts: raster.parts,
        values: values.collect(),
    }
}

/// The `SplitTerrain` command: makes a land of tiles of one terrain, in the cells of a `Cells` of its own.
pub fn split(world: &mut World, id: Id, across: u32) -> Result<Reply, CommandError> {
    const MOST: u32 = 64;
    let bad = |error: String| Err(CommandError::BadValue(error));
    let entity = bones::wake(world, id).ok_or(CommandError::NoEntity(id))?;
    let terrain = (world.get::<Terrain>(entity).cloned())
        .ok_or_else(|| CommandError::NoComponent("Terrain".into()))?;
    if world.get::<Inner>(entity).is_some() {
        return bad("the terrain is part of an instance: split it in that scene".into());
    }
    let size = terrain.size / across.max(1) as f32;
    let fits = size.x == size.y && size.x.fract() == 0.0 && (8.0..=4096.0).contains(&size.x);
    if !(2..=MOST).contains(&across) || !fits {
        return bad(format!(
            "this terrain of {} by {} m can't be cut into {across}: a tile is a square of whole metres, from 8 to 4096, and there are 2 to {MOST} to a side",
            terrain.size.x, terrain.size.y
        ));
    }
    let transform = *world.get::<Transform>(entity).expect("brought along");
    if transform.rotation != Quat::IDENTITY || transform.scale != Vec3::ONE {
        return bad("a land of tiles is neither turned nor scaled: take that off first".into());
    }
    let land = (world.get::<Ground>(entity))
        .and_then(|ground| world.resource::<Lands>().get(ground))
        .ok_or_else(|| {
            CommandError::File("the terrain is not there, as a picture of it can't be read".into())
        })?;
    let assets = world.resource::<Project>().0.join("assets");
    /// The least texels of a tile to a side.
    const LEAST: u32 = 64;
    let texels = |all: u32| all.div_ceil(across).next_power_of_two().max(LEAST);
    // Heights have one more, for the border.
    let heights = land.field.raster(&terrain);
    let mut kinds = vec![("heights", texels(heights.side - 1) + 1, heights)];
    if !terrain.weights.is_empty() {
        let weights = match world.resource::<Files>().draft(&terrain.weights) {
            Some(draft) => draft.clone(),
            None => raster_of_weights(&terrain.weights, &assets)?,
        };
        kinds.push(("weights", texels(weights.side), weights));
    }

    let first = -(across as i32 / 2);
    let tiles: Vec<UVec2> = (0..across * across)
        .map(|index| uvec2(index % across, index / across))
        .collect();
    let file = |land: &str, kind: &str, tile: UVec2| {
        let land = match kind {
            "heights" => land.to_owned(),
            kind => format!("{land}-{kind}"),
        };
        let name = Name {
            land: &land,
            at: tile.as_ivec2() + first,
            end: ".png",
        };
        name.file()
    };
    let files = world.resource::<Files>();
    let is_free = |land: &String| {
        kinds.iter().all(|(kind, ..)| {
            tiles.iter().all(|tile| {
                let file = file(land, kind, *tile);
                files.draft(&file).is_none() && !assets.join(file).exists()
            })
        })
    };
    let land = match &*terrain.heights {
        "" => "terrain/land",
        file => file.rsplit_once('.').map_or(file, |(land, _)| land),
    };
    let others = (2..).map(|number| format!("{land}-{number}"));
    let mut names = [land.to_owned()].into_iter().chain(others);
    let land = names.find(is_free).expect("one of so many");

    let made: Vec<(String, Raster)> = (tiles.par_iter())
        .flat_map_iter(|tile| {
            let one = |(kind, side, raster): &(&str, u32, Raster)| {
                (file(&land, kind, *tile), cut(raster, *tile, across, *side))
            };
            kinds.iter().map(one).collect::<Vec<_>>()
        })
        .collect();
    let mut files = world.resource_mut::<Files>();
    for (file, raster) in made {
        files.begin_draft(&file, raster, true);
    }

    let own = edit::read(world, id).expect("it is there");
    let name = own.components.get("Name").and_then(Value::as_str);
    let name = name.unwrap_or("Land").to_owned();
    let place = |at: Vec3| json!({"translation": at.to_array()});
    // From the middle of the terrain to that of the tile 0, 0, where the cell 0, 0 is.
    let middle = (across as f32 - 1.0) / 2.0 + first as f32;
    let middle = Vec3::new(-middle, 0.0, -middle) * size.x;
    let start = shape::translation(&own.components).unwrap_or_default() + middle;
    let cells = Components::from([
        ("Name".into(), json!(name)),
        ("Transform".into(), place(start)),
        (
            "Cells".into(),
            json!({"size": size.x, "reach": (size.x * 2.0).max(200.0)}),
        ),
    ]);
    // All that follows is one step to take back.
    let gesture = Some(Gesture {
        client: u64::MAX - 1,
        number: world.resource::<Ids>().next,
    });
    let spawn = |parent, components| Command::Spawn { components, parent };
    let cells = spawned(world, vec![spawn(own.parent, cells)], gesture)?[0];

    let ground = |tile: &UVec2| {
        let at = tile.as_ivec2() + first;
        let mut components = own.components.clone();
        let its = components.get_mut("Terrain").expect("asked above");
        its["size"] = json!(size.to_array());
        for (kind, ..) in &kinds {
            its[*kind] = json!(file(&land, kind, *tile));
        }
        components.insert("Name".into(), json!(format!("{name} {} {}", at.x, at.y)));
        let at = at.as_vec2() * size.x;
        components.insert("Transform".into(), place(vec3(at.x, 0.0, at.y)));
        spawn(Some(cells), components)
    };
    let edits = tiles.iter().map(ground).collect();
    let moved = spawned(world, edits, gesture).and_then(|tiles| {
        let below = world.get::<Children>(entity).into_iter().flatten();
        let below = below.filter(|child| world.get::<Inner>(**child).is_none());
        let mut edits = Vec::new();
        for child in below {
            let Some(SceneId(child_id)) = world.get(*child) else {
                continue;
            };
            let record = edit::read(world, *child_id).expect("it is there");
            // What grows on the ground grows on each tile; all else stays where it is.
            if world.get::<Scatter>(*child).is_some() {
                let grows = |tile: &Id| spawn(Some(*tile), record.components.clone());
                edits.extend(tiles.iter().map(grows));
                continue;
            }
            let at = shape::translation(&record.components).unwrap_or_default() - middle;
            edits.push(Command::Set {
                id: *child_id,
                component: "Transform".into(),
                path: "translation".into(),
                value: json!(at.to_array()),
            });
            edits.push(Command::Reparent {
                id: *child_id,
                parent: Some(cells),
            });
        }
        edits.push(Command::Despawn { id });
        spawned(world, edits, gesture)
    });
    if let Err(error) = moved {
        let _ = edit::undo(world);
        return Err(error);
    }
    Ok(Reply::Spawned(cells))
}

/// Carries out edits as one: the entities that they made.
fn spawned(
    world: &mut World,
    edits: Vec<Command>,
    gesture: Option<Gesture>,
) -> Result<Vec<Id>, CommandError> {
    let Reply::Batch(replies) = edit::carry_out(world, &Command::Batch { edits }, gesture)? else {
        unreachable!("a batch answers with a batch");
    };
    let id = |reply: &Reply| match reply {
        Reply::Spawned(id) => Some(*id),
        _ => None,
    };
    Ok(replies.iter().filter_map(id).collect())
}
