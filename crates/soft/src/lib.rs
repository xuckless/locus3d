//! What gives way: cloth, hair and jelly as particles that are held together, solved by XPBD in small steps, as in
//! "Small Steps in Physics Simulation" (Macklin and others, 2019) and "Ten Minute Physics" (Matthias Müller, MIT). There
//! are two solvers of the same steps in the same order: `gpu`, for games, and `cpu`, which is short and plain and says in
//! tests what the other has to do.

pub mod cpu;
pub mod gpu;

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use glam::{Quat, Vec3, Vec4};

/// Holds two particles as far apart as they were made.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Link {
    pub ends: [u32; 2],
    /// Below 0 once it is torn.
    pub length: f32,
    /// How far it gives way, in metres a newton. 0 not at all.
    pub give: f32,
}

/// Holds the volume between four particles.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Cell {
    pub corners: [u32; 4],
    /// In cubic metres; below zero if the corners go round the other way.
    pub volume: f32,
    /// How far it gives way, in cubic metres a pascal. 0 not at all.
    pub give: f32,
    pub unused: [f32; 2],
}

/// Where something else has a particle, such as an animation: at the end of the last tick, and at the end of this one.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Goal {
    pub from: Vec3,
    /// How far from there the particle may be, in metres. At 0 it is pinned.
    pub room: f32,
    pub to: Vec3,
    /// How fast it is drawn there, in metres a second squared for each metre that it is away. At 0 it is not.
    pub pull: f32,
}

impl Goal {
    /// For a particle that may go where it likes.
    pub const NONE: Self = Self {
        from: Vec3::ZERO,
        room: f32::MAX,
        to: Vec3::ZERO,
        pull: 0.0,
    };
}

/// Something that particles stay out of, and that goes from one place to another in a tick: a box, or with a radius all that
/// is as near as this to one. A box without a width or a depth makes a capsule, one without any size a ball.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Block {
    from: Vec3,
    radius: f32,
    from_turn: Quat,
    to: Vec3,
    unused: f32,
    to_turn: Quat,
    /// From its middle to its sides.
    half: Vec3,
    unused_too: f32,
}

impl Block {
    pub fn new([from, to]: [Pose; 2], half: Vec3, radius: f32) -> Self {
        // The shorter way round.
        let is_far = from.turn.dot(to.turn) < 0.0;
        Self {
            from: from.at,
            radius,
            from_turn: from.turn,
            to: to.at,
            to_turn: if is_far { -to.turn } else { to.turn },
            half,
            ..Self::default()
        }
    }
}

/// Where something is and how it is turned.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub at: Vec3,
    pub turn: Quat,
}

/// Points of a strand of hair.
pub const POINTS: usize = 12;

/// Heights to a side of a `Ground`.
pub const PATCH: usize = 16;

/// What is below, as a square of heights.
#[derive(Clone, Debug, PartialEq)]
pub struct Ground {
    /// Its corner. The first height is half a cell from there along X and Z, the next ones follow along X.
    pub corner: Vec3,
    /// How far they are from each other.
    pub cell: f32,
    /// Above the corner, `PATCH` times `PATCH`.
    pub heights: Vec<f32>,
}

/// How a thing gets into a tick.
#[repr(u32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Start {
    /// Not at all: it stays as it is.
    Asleep,
    #[default]
    Goes,
    /// It lies where its goals are, and rests.
    Anew,
}

/// What is around one thing in a tick, and what it is like.
#[derive(Clone, Debug, PartialEq)]
pub struct Around {
    pub start: Start,
    /// By this all of it was moved since the last tick, as someone who is put somewhere else takes his cape along.
    pub carried: Pose,
    /// This is added to how fast each particle goes, as `carried` turns that too.
    pub gains: Vec3,
    pub gravity: Vec3,
    pub wind: Vec3,
    /// How much the wind against its face moves a particle, a metre: by this times the square of how fast that is. One that
    /// is in no triangle has no face, and takes over this much of the wind in a second.
    pub drag: f32,
    /// How much of its speed it loses in a second.
    pub calm: f32,
    /// How much of the way along a block that carries it, from 0 to 1.
    pub friction: f32,
    /// How far particles stay away from what they stay out of, in metres.
    pub thick: f32,
    /// How far they stay away from each other. With 0 they don't.
    pub apart: f32,
    /// A link that is so many times as long as it was made is torn. With 0 none ever is.
    pub tears: f32,
    pub blocks: Vec<Block>,
    pub ground: Option<Ground>,
}

impl Default for Around {
    fn default() -> Self {
        Self {
            start: Start::Goes,
            carried: Pose::default(),
            gains: Vec3::ZERO,
            gravity: Vec3::Y * -9.81,
            wind: Vec3::ZERO,
            drag: 0.5,
            calm: 0.2,
            friction: 0.3,
            thick: 0.005,
            apart: 0.0,
            tears: 0.0,
            blocks: Vec::new(),
            ground: None,
        }
    }
}

/// How long a tick is, for all things.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tick {
    pub seconds: f32,
    /// Into how many small steps it is parted. More is stiffer.
    pub steps: u32,
}

impl Default for Tick {
    fn default() -> Self {
        Self {
            seconds: 1.0 / 60.0,
            steps: 8,
        }
    }
}

/// Things of one kind, in groups of which no two share a particle: those of a group can be solved at once.
#[derive(Clone, Debug, PartialEq)]
pub struct Groups<T> {
    pub all: Vec<T>,
    pub groups: Vec<Range<usize>>,
}

impl<T: Copy> Groups<T> {
    fn new<const N: usize>(all: &[T], particles: usize, of: impl Fn(&T) -> [u32; N]) -> Self {
        // For each group, the particles that have something in it.
        let mut taken: Vec<Vec<bool>> = Vec::new();
        let mut parted: Vec<Vec<T>> = Vec::new();
        for one in all {
            let own = of(one).map(|index| index as usize);
            let free = |taken: &Vec<bool>| own.iter().all(|index| !taken[*index]);
            let group = taken.iter().position(free).unwrap_or_else(|| {
                taken.push(vec![false; particles]);
                parted.push(Vec::new());
                taken.len() - 1
            });
            for index in own {
                taken[group][index] = true;
            }
            parted[group].push(*one);
        }
        let mut start = 0;
        let groups = parted.iter().map(|group| {
            start += group.len();
            start - group.len()..start
        });
        Self {
            groups: groups.collect(),
            all: parted.concat(),
        }
    }
}

/// How a thing is made. It does not change while it moves, but for links that tear.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// Where the particles begin, with how light each is: one by its mass in kilograms, or 0 for one that only its goal
    /// moves.
    pub particles: Vec<Vec4>,
    pub links: Groups<Link>,
    pub cells: Groups<Cell>,
    /// The two others of each triangle that a particle is in, by which it knows what way it faces.
    pub fans: Vec<Vec<[u32; 2]>>,
}

impl Shape {
    /// Refuses what points at particles that are not there.
    pub fn new(
        particles: Vec<Vec4>,
        links: &[Link],
        cells: &[Cell],
        triangles: &[[u32; 3]],
    ) -> Result<Self, String> {
        let used = (links.iter().flat_map(|link| link.ends))
            .chain(cells.iter().flat_map(|cell| cell.corners))
            .chain(triangles.iter().flatten().copied());
        let count = particles.len();
        if let Some(wrong) = used.max().filter(|index| *index as usize >= count) {
            return Err(format!("there is no particle {wrong}, only {count}"));
        }
        let mut fans = vec![Vec::new(); count];
        for [a, b, c] in triangles.iter().copied() {
            for (own, next, last) in [(a, b, c), (b, c, a), (c, a, b)] {
                fans[own as usize].push([next, last]);
            }
        }
        Ok(Self {
            links: Groups::new(links, count, |link| link.ends),
            cells: Groups::new(cells, count, |cell| cell.corners),
            particles,
            fans,
        })
    }

    /// A cloth of these triangles: every side of one holds its length, and what is on both sides of it holds how far the
    /// cloth is bent. `light` is how light each particle is.
    pub fn cloth(
        places: &[Vec3],
        light: &[f32],
        triangles: &[[u32; 3]],
        [stretches, bends]: [f32; 2],
    ) -> Result<Self, String> {
        let far = |a: u32, b: u32| places[a as usize].distance(places[b as usize]);
        // The corners across from each side.
        let mut sides: BTreeMap<[u32; 2], Vec<u32>> = BTreeMap::new();
        for [a, b, c] in triangles.iter().copied() {
            for (one, other, across) in [(a, b, c), (b, c, a), (c, a, b)] {
                let side = [one.min(other), one.max(other)];
                sides.entry(side).or_default().push(across);
            }
        }
        let link = |ends: [u32; 2], give| Link {
            ends,
            length: far(ends[0], ends[1]),
            give,
        };
        let held = sides.keys().map(|side| link(*side, stretches));
        let bent = sides.values().filter_map(|across| match across[..] {
            [a, b] if a != b && !sides.contains_key(&[a.min(b), a.max(b)]) => {
                Some(link([a, b], bends))
            }
            _ => None,
        });
        let links: Vec<Link> = held.chain(bent).collect();
        let particles = places.iter().zip(light);
        let particles = particles.map(|(place, light)| place.extend(*light));
        Self::new(particles.collect(), &links, &[], triangles)
    }
}

/// Which of these places are one: a mesh has a corner several times, once for each way it faces or for each piece of its
/// picture. Gives the places without the doubles, and for each corner which of them it is.
pub fn weld(corners: &[Vec3]) -> (Vec<Vec3>, Vec<u32>) {
    let mut known = HashMap::new();
    let mut places = Vec::new();
    let of = corners.iter().map(|corner| {
        *known
            .entry(corner.to_array().map(f32::to_bits))
            .or_insert_with(|| {
                places.push(*corner);
                places.len() as u32 - 1
            })
    });
    let of = of.collect();
    (places, of)
}
