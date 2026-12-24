//! Sculpting: what a pass of the brush makes of the ground.

use std::collections::BTreeMap;

use bevy::prelude::*;
use locus_protocol::{Brush, Command, CommandError, Id, Reply};
use rayon::prelude::*;
use serde_json::json;

use super::files::{Files, Raster, SQUARE, Squares, put};
use super::{Ground, LAYERS, Lands, Terrain, pictures};
use crate::cameras::place;
use crate::edit::{self, Gesture, State};
use crate::ids::Ids;
use crate::script::Project;

/// What sculpting writes heights and weights to, by the ends of the files' names.
const HEIGHTS: &[&str] = &[".png", ".raw", ".r16"];
const WEIGHTS: &[&str] = &[".png"];

/// The places in the world that a brush goes through.
pub enum Along<'a> {
    /// As strong everywhere on the way.
    Line(&'a [[f32; 3]]),
    /// The strength is shared out over the way from one to the other: what a hand does that moves on in the meantime.
    /// Moves one after the other, each as strong as it is long, leave even ground.
    Move([[f32; 3]; 2]),
}

/// How much there is of a brush at a distance from its middle, of which its rim is 1 away.
fn at_distance(distance: f32) -> f32 {
    let near = (1.0 - distance).max(0.0);
    near * near * (3.0 - 2.0 * near)
}

/// The mean of `at_distance` for a brush that passes on a straight line, at its nearest so far `away`, `from` so far before
/// that `to` so far behind it.
fn passing(away: f32, from: f32, to: f32) -> f32 {
    /// Shorter ways are a place, else rounding is all that counts.
    const SHORT: f32 = 0.01;
    if to - from < SHORT {
        return at_distance(away.hypot(from.midpoint(to)));
    }
    let reach = (1.0 - away * away).max(0.0).sqrt();
    let square = away * away;
    // The integral of 1 - 3 d² + 2 d³, which is the same, with d² = away² + s².
    let sum = |s: f32| {
        let distance = away.hypot(s);
        let bend = 3.0 * square * square * (s / away.max(f32::EPSILON)).asinh();
        s - 3.0 * square * s - s.powi(3)
            + (s * (2.0 * s * s + 5.0 * square) * distance + bend) / 4.0
    };
    (sum(to.clamp(-reach, reach)) - sum(from.clamp(-reach, reach))) / (to - from)
}

/// A brush on its way over a picture, in metres on the ground.
struct Pass {
    along: Vec<Vec2>,
    /// As `Along::Move` has it.
    moves: bool,
    radius: f32,
    /// Where the first texel is, and from one to the next.
    first: Vec2,
    step: Vec2,
}

impl Pass {
    /// 1 where the brush goes, 0 at its rim and beyond.
    fn weight(&self, x: u32, z: u32) -> f32 {
        let at = self.first + uvec2(x, z).as_vec2() * self.step;
        if self.moves {
            let [from, to] = [self.along[0], self.along[1]].map(|end| (end - at) / self.radius);
            let way = (to - from).normalize_or(Vec2::X);
            return passing(from.perp_dot(way).abs(), from.dot(way), to.dot(way));
        }
        let to_piece = |piece: &[Vec2]| {
            let (from, way) = (piece[0], piece[piece.len() - 1] - piece[0]);
            let part = (at - from).dot(way) / way.length_squared().max(f32::MIN_POSITIVE);
            at.distance(from + way * part.clamp(0.0, 1.0))
        };
        let pieces = self.along.windows(self.along.len().min(2));
        let distance = pieces.map(to_piece).fold(f32::INFINITY, f32::min);
        at_distance(distance / self.radius)
    }

    /// The least and the greatest texel that it can reach; the least is above if there is none.
    fn reach(&self, side: u32) -> (IVec2, IVec2) {
        let low = self
            .along
            .iter()
            .copied()
            .reduce(Vec2::min)
            .expect("checked")
            - self.radius;
        let high = self
            .along
            .iter()
            .copied()
            .reduce(Vec2::max)
            .expect("checked")
            + self.radius;
        let on = |at: Vec2| (at - self.first) / self.step;
        (
            on(low).ceil().as_ivec2().max(IVec2::ZERO),
            on(high)
                .floor()
                .as_ivec2()
                .min(IVec2::splat(side as i32 - 1)),
        )
    }
}

/// What becomes of a texel, by how much of the brush is there.
enum Change {
    Add(f32),
    /// Towards this value.
    To(Vec<f32>),
    /// Towards the mean of those up to so many texels away.
    Even(i32),
}

impl Change {
    fn of(&self, raster: &Raster, x: u32, z: u32, share: f32) -> Vec<f32> {
        let now = raster.at(x, z);
        let towards = |goal: &[f32]| {
            let pairs = now.iter().zip(goal);
            pairs
                .map(|(now, goal)| now + (goal - now) * share)
                .collect()
        };
        match self {
            Self::Add(most) => vec![(now[0] + most * share).clamp(0.0, 1.0)],
            Self::To(goal) => towards(goal),
            Self::Even(reach) => {
                let last = raster.side as i32 - 1;
                let near = |at: u32| (at as i32 - reach).max(0)..=(at as i32 + reach).min(last);
                let (mut sum, mut count) = (0.0, 0.0);
                for z in near(z) {
                    for x in near(x) {
                        sum += raster.at(x as u32, z as u32)[0];
                        count += 1.0;
                    }
                }
                towards(&[sum / count])
            }
        }
    }
}

/// The squares that change, as they are after it.
fn squares(
    raster: &Raster,
    pass: &Pass,
    change: &Change,
    strength: f32,
) -> Vec<([u32; 2], Vec<f32>)> {
    let (low, high) = pass.reach(raster.side);
    if low.cmpgt(high).any() {
        return Vec::new();
    }
    let (from, to) = (low.as_uvec2() / SQUARE, high.as_uvec2() / SQUARE);
    let all: Vec<[u32; 2]> = (from.y..=to.y)
        .flat_map(|z| (from.x..=to.x).map(move |x| [x, z]))
        .collect();
    let changed = all.into_par_iter().filter_map(|[left, back]| {
        let end = |from: u32| ((from + 1) * SQUARE).min(raster.side);
        let mut new = Vec::new();
        for z in back * SQUARE..end(back) {
            for x in left * SQUARE..end(left) {
                match pass.weight(x, z) * strength {
                    0.0 => new.extend(raster.at(x, z)),
                    share => new.extend(change.of(raster, x, z, share)),
                }
            }
        }
        (new != raster.square([left, back])).then_some(([left, back], new))
    });
    changed.collect()
}

/// A name in the project's assets that nothing has yet.
fn free_name(world: &World, kind: &str) -> String {
    let assets = world.resource::<Project>().0.join("assets");
    let files = world.resource::<Files>();
    let names = (1..).map(|number| match number {
        1 => format!("terrain/{kind}.png"),
        number => format!("terrain/{kind}-{number}.png"),
    });
    let is_free = |name: &String| files.draft(name).is_none() && !assets.join(name).exists();
    names.into_iter().find(is_free).expect("one of so many")
}

/// Whether a terrain is still being read, so that sculpting it has to wait.
pub fn waits(world: &mut World, id: Id) -> bool {
    let entity = world.resource::<Ids>().get(id);
    entity.is_some_and(|entity| world.get::<Terrain>(entity).is_some()) && !super::settle(world)
}

pub fn sculpt(
    world: &mut World,
    id: Id,
    brush: Brush,
    along: Along,
    radius: f32,
    strength: f32,
    gesture: Option<Gesture>,
) -> Result<Reply, CommandError> {
    let bad = |error: &str| Err(CommandError::BadValue(error.into()));
    let (along, moves) = match &along {
        Along::Line(places) => (*places, false),
        Along::Move(ends) => (&ends[..], true),
    };
    let entity = (world.resource::<Ids>().get(id)).ok_or(CommandError::NoEntity(id))?;
    let mut terrain = (world.get::<Terrain>(entity).cloned())
        .ok_or_else(|| CommandError::NoComponent("Terrain".into()))?;
    let is_finite = along.iter().all(|at| Vec3::from(*at).is_finite());
    if along.is_empty() || !is_finite {
        return bad("`along` needs at least one place, such as [[10, 0, -4]]");
    }
    if !(radius > 0.0 && radius.is_finite()) {
        return bad("`radius` is above zero, in metres");
    }
    let in_metres = matches!(brush, Brush::Raise | Brush::Lower);
    if !(strength >= 0.0 && strength.is_finite() && (in_metres || strength <= 1.0)) {
        return bad("`strength` is not below zero, and with smooth, flatten and paint at most 1");
    }
    if terrain.height == 0.0 {
        return bad(
            "the Terrain's `height` is 0, which leaves no room for hills: set how high white is",
        );
    }
    let paints = matches!(brush, Brush::Paint { .. });
    if !paints && terrain.heights.is_empty() && terrain.depth == 0.0 {
        // Else it would be at its lowest, and could only be raised.
        terrain.depth = terrain.height / 4.0;
    }
    let land = (world.get::<Ground>(entity))
        .and_then(|ground| world.resource::<Lands>().get(ground))
        .ok_or_else(|| {
            CommandError::File("the terrain is not there, as a picture of it can't be read".into())
        })?;

    // Metres on the ground, however the terrain is scaled.
    let place = place(world, entity).affine();
    let scale = vec3(
        place.x_axis.length(),
        place.y_axis.length(),
        place.z_axis.length(),
    );
    if scale.min_element() == 0.0 {
        return bad("the terrain is scaled to nothing");
    }
    let from_world = place.inverse();
    let there: Vec<Vec3> = (along.iter())
        .map(|at| from_world.transform_point3(Vec3::from(*at)))
        .collect();

    let (kind, file, ends) = match paints {
        true => ("weights", &terrain.weights, WEIGHTS),
        false => ("heights", &terrain.heights, HEIGHTS),
    };
    if !file.is_empty() && !ends.iter().any(|end| file.ends_with(end)) {
        return bad(&format!(
            "{file} can't be written: to be sculpted, {kind} are in a file that ends with one of {ends:?}"
        ));
    }
    let change = match brush {
        Brush::Raise => Change::Add(1.0 / scale.y / terrain.height),
        Brush::Lower => Change::Add(-1.0 / scale.y / terrain.height),
        Brush::Smooth => {
            /// More is slow, and changes little.
            const MOST: i32 = 8;
            let texels = radius / (land.field.step() * scale.xz()).max_element() / 6.0;
            Change::Even((texels as i32).clamp(1, MOST))
        }
        Brush::Flatten { height } => {
            let first = there[0];
            let goal = match height {
                Some(height) => {
                    let [x, _, z] = along[0];
                    from_world.transform_point3(vec3(x, height, z)).y
                }
                None => match land.field.at(first.xz()) {
                    Some((height, _)) => height,
                    None => return bad("the first place is not on the terrain: say `height`"),
                },
            };
            Change::To(vec![terrain.share(goal)])
        }
        Brush::Paint { surface } => {
            let mut only = vec![0.0; LAYERS];
            match terrain.surfaces.get(surface as usize) {
                Some(_) => only[surface as usize] = 1.0,
                None => {
                    return bad(&format!(
                        "the Terrain has {} surfaces, and the first is 0",
                        terrain.surfaces.len()
                    ));
                }
            }
            Change::To(only)
        }
    };

    let is_named = !file.is_empty();
    let name = match is_named {
        true => file.clone(),
        false => free_name(world, kind),
    };
    let new = match (world.resource::<Files>().draft(&name), kind) {
        (Some(_), _) => None,
        (None, "heights") => Some(land.field.raster(&terrain)),
        (None, _) if is_named => {
            let assets = world.resource::<Project>().0.join("assets");
            let weights = pictures::read_weights(&name, &assets).map_err(CommandError::File)?;
            Some(Raster {
                side: weights.width(),
                parts: LAYERS,
                values: (weights.into_raw().par_iter())
                    .map(|byte| f32::from(*byte) / 255.0)
                    .collect(),
            })
        }
        (None, _) => {
            let side = land.field.cells.next_power_of_two();
            let texels = (side * side) as usize;
            Some(Raster {
                side,
                parts: LAYERS,
                values: [1.0, 0.0, 0.0, 0.0].repeat(texels),
            })
        }
    };
    let raster = match &new {
        Some(raster) => raster,
        None => world.resource::<Files>().draft(&name).expect("just seen"),
    };
    let ground = terrain.size * scale.xz();
    // Heights are at the corners of the grid, weights in the middle of their texels.
    let (step, first) = match raster.parts {
        1 => (ground / (raster.side - 1) as f32, 0.0),
        _ => (ground / raster.side as f32, 0.5),
    };
    let pass = Pass {
        along: there.iter().map(|at| at.xz() * scale.xz()).collect(),
        moves,
        radius,
        first: step * first - ground / 2.0,
        step,
    };
    let after = squares(raster, &pass, &change, strength);
    let before: Squares = (after.iter())
        .map(|(at, _)| ((name.clone(), *at), raster.square(*at)))
        .collect();
    let after: Squares = (after.into_iter())
        .map(|(at, new)| ((name.clone(), at), new))
        .collect();

    if let Some(raster) = new {
        world.resource_mut::<Files>().begin_draft(&name, raster);
    }
    // Before the terrain names the picture and reads it.
    put(world, &after);
    let (before_it, after_it) = match is_named || after.is_empty() {
        true => (BTreeMap::new(), BTreeMap::new()),
        false => {
            let set = |path: &str, value| Command::Set {
                id,
                component: "Terrain".into(),
                path: path.into(),
                value,
            };
            let edits = vec![set("depth", json!(terrain.depth)), set(kind, json!(name))];
            let (_, before, after) = edit::change(world, &Command::Batch { edits })?;
            (before, after)
        }
    };
    let state = |records, ground| State {
        records,
        ground,
        ..default()
    };
    edit::note(
        world,
        state(before_it, before),
        state(after_it, after),
        gesture,
    );
    Ok(Reply::Done)
}
