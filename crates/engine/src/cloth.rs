//! Cloth and hair: capes, skirts, flags and strands that hang, fall and blow. After each tick this says where the animation wants
//! every point of them and what is around it; the GPU works out the rest (`locus_soft`), and `draw` puts that into the mesh. It
//! is only for the eye: nothing in a game can depend on it, and without a GPU they move as the model has them.

mod cut;
mod draw;
pub mod hair;

use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use avian3d::parry::shape::TypedShape;
use avian3d::prelude::{Collider, ColliderAabb, Gravity, SpatialQuery, SpatialQueryFilter};
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{NoAutoAabb, RenderLayers, VisibilitySystems};
use bevy::ecs::system::SystemState;
use bevy::math::Affine3A;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use locus_protocol::Id;
use locus_soft::{Around, Block, Goal, Ground, PATCH, Pose, Shape as Sewn, Start};

use crate::animation::share;
use crate::bones::{Bones, Skin};
use crate::cameras::place;
use crate::effect::ground;
use crate::environment::Environment;
use crate::ids::{Ids, SceneId};
use crate::instance::Inner;
use crate::mode::Game;
use crate::model::{self, Part};
use crate::ragdoll::pieces;
use crate::shape::Shape;
use crate::{Screen, feet, jiggle, levels, script};

use cut::Cut;
pub use draw::places;
use hair::{Hair, HairMaterial};

/// Has what the entity shows move as cloth while the game runs: a cape, a skirt or a flag. It is on the node of a `Model`
/// that is the cloth, or on a `Shape`, of which a Plane makes a flag. It keeps off the body of the figure that it is on, off
/// what is `Solid` and off the ground.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Cloth {
    pub held: Held,
    /// In kilograms a square metre: 0.1 silk, 0.3 cotton, 1 leather. The lighter, the more the wind does.
    pub weight: f32,
    /// How stiff it is, from 0 for silk to 1 for leather.
    pub stiff: f32,
    /// Where a mask says less than 1, how far the cloth may be from where the model has it, in metres: at 0.5 half as far
    /// as this. At 0 it is free.
    pub loose: f32,
    /// How far it stays away from what it lies on, in metres.
    pub thick: f32,
    /// Whether it stays out of itself. That costs about as much again.
    pub folds: bool,
    /// So many times as long as it was made, it tears. With 0 it never does.
    pub tears: f32,
    /// How fine the cloth of a `Shape` is, in metres from one point to the next. A model is as fine as it was made.
    pub fine: f32,
}

/// By what a cloth hangs.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Held {
    /// By the vertex mask that the model has: in Blender the pin group of a Cloth modifier, or a vertex group named Pin.
    /// Without one, by its edge.
    #[default]
    Mask,
    /// By its upper edge or, if it lies flat, by the one toward -Z.
    Edge,
    /// By the two ends of that edge.
    Corners,
}

impl Default for Cloth {
    fn default() -> Self {
        Self {
            held: Held::Mask,
            weight: 0.3,
            stiff: 0.3,
            loose: 0.3,
            thick: 0.01,
            folds: false,
            tears: 0.0,
            fine: 0.06,
        }
    }
}

pub fn check_cloth(cloth: &mut Cloth) -> Result<(), String> {
    let is_right = cloth.weight >= 0.01
        && (0.0..=1.0).contains(&cloth.stiff)
        && cloth.loose >= 0.0
        && (0.0..=0.2).contains(&cloth.thick)
        && (cloth.tears == 0.0 || cloth.tears > 1.0)
        && cloth.fine >= 0.01;
    is_right.then_some(()).ok_or(
        "a cloth weighs 0.01 or more and is stiff from 0 to 1, loose is 0 or more, thick from 0 to 0.2, tears 0 or above 1, and fine 0.01 or more".into(),
    )
}

/// How many small steps a tick has: so stiff is what is not to stretch.
const STEPS: u32 = 12;
/// What air does to a cloth of a kilogram a square metre: half its density, times how badly a sheet cuts through it.
const AIR: f32 = 0.7;
/// The forms of a body are a little thinner than the body in its clothes. A strand may go into those a little.
const CLOTHES: f32 = 1.15;
const CALM: f32 = 0.5;
const FRICTION: f32 = 0.4;
/// Hair takes over so much of the wind in a second.
const HAIR_AIR: f32 = 4.0;
/// This share of how a head turns takes its hair along as it is, and all that is more than so many radians in a tick: hair
/// that lags behind a sudden turn would lie over the face.
const HAIR_TURNS: f32 = 0.7;
const HAIR_LAGS: f32 = 0.012;
/// How far strands stay off a body.
const HAIR_THICK: f32 = 0.004;
/// Farther than this in one tick, in metres, nobody went: it was put somewhere else, and the cloth with it.
const LEAP: f32 = 1.0;
/// From here on, in metres, cloth and hair go as their model has them; a little nearer they are free again.
const FAR: f32 = 40.0;
const HAIR_FAR: f32 = 15.0;
/// After so many ticks the ground is measured anew.
const LOOKS: u32 = 30;
/// After so many ticks in which nothing around it changed it has come to rest, and sleeps until something does.
const REST: u32 = 600;

/// The form of something that cloth stays out of, as its entity sees it: a box with round corners, of half this size and
/// with this radius.
#[derive(Clone, Copy)]
struct Form {
    at: Isometry3d,
    half: Vec3,
    radius: f32,
}

/// What something that gives way is.
#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Cloth(Cloth),
    Hair(Hair),
}

impl Kind {
    /// Whether it can become the other without beginning anew.
    fn goes_on_as(&self, other: &Self) -> bool {
        match (self, other) {
            // What is asked of it may tear a cloth that hangs already.
            (Self::Cloth(own), Self::Cloth(other)) => {
                *own == Cloth {
                    tears: own.tears,
                    ..other.clone()
                }
            }
            _ => self == other,
        }
    }

    fn thick(&self) -> f32 {
        match self {
            Self::Cloth(cloth) => cloth.thick,
            Self::Hair(_) => HAIR_THICK,
        }
    }

    /// How much thicker than the forms of a body what is under it is.
    fn clothes(&self) -> f32 {
        match self {
            Self::Cloth(_) => CLOTHES,
            Self::Hair(_) => 1.0,
        }
    }

    fn far(&self) -> f32 {
        match self {
            Self::Cloth(_) => FAR,
            // A phone's GPU has enough to do.
            Self::Hair(_) if cfg!(target_os = "android") => 0.0,
            Self::Hair(_) => HAIR_FAR,
        }
    }
}

/// Which mesh is seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Seen {
    /// That of the model.
    Own,
    /// The one that the solver moves.
    Free,
    /// The one that stands for hair from afar.
    Afar,
}

/// On a part whose mesh is a cloth or hair now.
#[derive(Component)]
pub struct Worn {
    kind: Kind,
    /// The mesh that it was made from.
    from: Handle<Mesh>,
    cut: Arc<Cut>,
    /// Its place among all that the GPU has.
    slot: usize,
    shown: Entity,
    afar: Option<Entity>,
    seen: Seen,
    /// The figure that it is on, or itself.
    top: Entity,
    /// The body of that figure: bones with their forms.
    body: Vec<(Entity, Form)>,
    /// None until its first tick.
    last: Option<Last>,
    /// Around the points that it hangs by, and where the part was then.
    around: ColliderAabb,
    at: Vec3,
    /// By this the world was moved since the last tick.
    shifted: Vec3,
    is_far: bool,
    is_awake: bool,
    /// For so many ticks nothing around it has changed.
    still: u32,
}

/// How things were at the end of the last tick that it was awake in.
struct Last {
    goals: Vec<Vec3>,
    top: Affine3A,
    /// All that it had to stay out of.
    near: Vec<(Entity, Isometry3d)>,
    ground: Option<Ground>,
    /// Gravity and wind.
    forces: [Vec3; 2],
    /// How what it hangs by was turned.
    head: Quat,
    /// The ticks since the ground was measured.
    old: u32,
}

/// A mesh that shows a cloth or hair, below the part that it takes the place of.
#[derive(Component)]
pub struct Shown;

/// On a part that something else is shown for.
#[derive(Component)]
pub struct Draped;

/// One thing on the GPU, or a place for the next one of the same shape.
#[derive(Clone)]
struct Slot {
    shape: Arc<Sewn>,
    /// Which cloth it is, counted from the first in this game.
    count: u64,
    part: Option<Entity>,
}

/// What a tick has of a slot.
struct Went {
    slot: usize,
    around: Around,
    goals: Vec<Goal>,
}

/// All cloths of the game.
#[derive(Resource, Default)]
struct Wardrobe {
    slots: Vec<Slot>,
    count: u64,
    /// What the GPU has yet to do.
    ticks: Vec<Vec<Went>>,
}

pub fn plugin(app: &mut App) {
    // Without a GPU nobody sees it.
    if *app.world().resource::<Screen>() == Screen::NoGpu {
        return;
    }
    app.init_resource::<Wardrobe>()
        .add_systems(
            FixedPostUpdate,
            drape.after(jiggle::swing).before(script::deliver),
        )
        .add_systems(
            PostUpdate,
            (wear, show)
                .chain()
                .after(TransformSystems::Propagate)
                .after(VisibilitySystems::VisibilityPropagate)
                .before(levels::choose)
                .before(VisibilitySystems::CheckVisibility),
        )
        .add_plugins((draw::plugin, hair::plugin));
}

/// Moves what cloths remember of the world. The points themselves come along in the next tick.
pub fn move_by(world: &mut World, by: Vec3) {
    for mut worn in world.query::<&mut Worn>().iter_mut(world) {
        worn.around = ColliderAabb::from_min_max(worn.around.min + by, worn.around.max + by);
        worn.at += by;
        worn.shifted += by;
        let Some(last) = &mut worn.last else {
            continue;
        };
        last.goals.iter_mut().for_each(|goal| *goal += by);
        last.top.translation += Vec3A::from(by);
        for (_, at) in &mut last.near {
            at.translation += Vec3A::from(by);
        }
        if let Some(ground) = &mut last.ground {
            ground.corner += by;
        }
    }
}

/// The game is over: all is as the models have it. Hair is seen as strands then too, but nothing moves it.
pub fn end(world: &mut World) {
    for mut worn in world.query::<&mut Worn>().iter_mut(world) {
        worn.last = None;
    }
    if let Some(mut wardrobe) = world.get_resource_mut::<Wardrobe>() {
        wardrobe.ticks.clear();
    }
}

fn undress(world: &mut World, part: Entity) {
    let mut part = world.entity_mut(part);
    let worn = part.take::<Worn>();
    if part.take::<Draped>().is_some() {
        part.remove::<RenderLayers>();
    }
    if let Some(worn) = worn {
        for shown in [Some(worn.shown), worn.afar].into_iter().flatten() {
            world.despawn(shown);
        }
    }
}

/// The parts of an entity, with the mesh of each.
fn parts(world: &World, entity: Entity) -> Vec<(Entity, Handle<Mesh>)> {
    let children = world.get::<Children>(entity).into_iter().flatten().copied();
    let own = world.get::<Shape>(entity).map(|_| entity);
    let parts = children.filter(|child| {
        let child = world.entity(*child);
        child.contains::<Part>() && !child.contains::<levels::Far>()
    });
    let with_mesh = |part| Some((part, model::first_mesh(world, part)?.clone()));
    own.into_iter().chain(parts).filter_map(with_mesh).collect()
}

struct Job {
    part: Entity,
    worn: Worn,
    went: Option<Went>,
}

/// Cuts what is new and puts away what is gone. Cloth is only cloth while the game runs.
fn wear(world: &mut World) {
    let runs = !matches!(world.resource::<Game>(), Game::Edit);
    let mut all = world.query::<(&SceneId, Entity, Option<&Cloth>, Option<&Hair>)>();
    let mut wanted: Vec<(Id, Entity, Kind)> = Vec::new();
    for (id, entity, cloth, hair) in all.iter(world) {
        let cloth = cloth.filter(|_| runs).cloned().map(Kind::Cloth);
        let kind = cloth.or_else(|| hair.cloned().map(Kind::Hair));
        wanted.extend(kind.map(|kind| (id.0, entity, kind)));
    }
    wanted.sort_unstable_by_key(|(id, ..)| *id);
    let mut parts_of_all: Vec<(Entity, Handle<Mesh>, Entity, Kind)> = Vec::new();
    for (_, entity, kind) in wanted {
        let parts = parts(world, entity).into_iter();
        parts_of_all.extend(parts.map(|(part, mesh)| (part, mesh, entity, kind.clone())));
    }
    let wanted = parts_of_all;
    let mut known = world.query::<(Entity, &Worn)>();
    let gone: Vec<Entity> = (known.iter(world))
        .filter(|(own, worn)| {
            let is_same = |(part, mesh, _, kind): &(Entity, Handle<Mesh>, Entity, Kind)| {
                part == own && *mesh == worn.from && worn.kind.goes_on_as(kind)
            };
            !wanted.iter().any(is_same)
        })
        .map(|(part, _)| part)
        .collect();
    for part in gone {
        undress(world, part);
    }
    world.resource_scope(|world, mut wardrobe: Mut<Wardrobe>| {
        // Also those whose part is gone altogether.
        for slot in &mut wardrobe.slots {
            slot.part = (slot.part).filter(|part| world.get::<Worn>(*part).is_some());
        }
        if wanted.is_empty() {
            wardrobe.slots.clear();
        }
        for (part, mesh, entity, kind) in wanted {
            if let Some(mut worn) = world.get_mut::<Worn>(part) {
                if worn.kind != kind {
                    (worn.kind, worn.still) = (kind, 0);
                }
            } else if let Some(worn) = begin(world, &mut wardrobe, part, mesh, entity, kind) {
                world.entity_mut(part).insert(worn);
            }
        }
    });
}

fn drape(world: &mut World, space: &mut SystemState<SpatialQuery>) {
    wear(world);
    let mut wardrobe = world.remove_resource::<Wardrobe>().expect("a GPU has it");
    let mut jobs: Vec<Job> = Vec::new();
    for slot in &wardrobe.slots {
        let Some(part) = slot.part else {
            continue;
        };
        if world.get::<Worn>(part).is_some_and(|worn| worn.is_awake) {
            let worn = world.entity_mut(part).take::<Worn>();
            jobs.push(Job {
                part,
                worn: worn.expect("just asked for"),
                went: None,
            });
        }
    }
    let gravity = world.resource::<Gravity>().0;
    let wind = wind(world);
    let seen = &*world;
    let binds = seen.resource::<Assets<SkinnedMeshInverseBindposes>>();
    if let Ok(space) = space.get(seen) {
        share(&mut jobs, |job| {
            job.went = job
                .worn
                .work(seen, &space, binds, job.part, [gravity, wind]);
        });
    }
    let mut tick = Vec::new();
    for job in jobs {
        tick.extend(job.went);
        world.entity_mut(job.part).insert(job.worn);
    }
    wardrobe.ticks.push(tick);
    world.insert_resource(wardrobe);
}

/// The wind of the environment, which comes in gusts: the same in every run.
fn wind(world: &mut World) -> Vec3 {
    let mut around = world.query::<&Environment>();
    let wind = (around.iter(world).next()).map_or(Vec3::ZERO, |around| around.wind);
    let time = world.resource::<Time>().elapsed_secs();
    let gust = 1.0 + 0.3 * (time * 1.7).sin() + 0.2 * (time * 4.3 + 1.0).sin();
    let side = 0.2 * (time * 2.9).sin();
    (wind + Vec3::Y.cross(wind) * side) * gust
}

/// What the corners of a mesh are multiplied with: one for each bone, or one for all.
fn matrices(
    world: &World,
    binds: &Assets<SkinnedMeshInverseBindposes>,
    part: Entity,
) -> Vec<Affine3A> {
    let own = world.get::<SkinnedMesh>(part);
    let binds = own.and_then(|own| binds.get(&own.inverse_bindposes));
    let skin = world.get::<Skin>(part);
    let skin = skin.and_then(|skin| Some((skin, world.get::<Bones>(skin.figure)?, binds?)));
    match skin {
        Some((skin, bones, binds)) => (skin.bones.iter().zip(binds.iter()))
            .map(|(bone, bind)| {
                let bone = bone.and_then(|bone| bones.found(skin.figure, bone));
                let place = bone.map_or(Affine3A::IDENTITY, |bone| place(world, bone).affine());
                place * Affine3A::from_mat4(*bind)
            })
            .collect(),
        None => vec![place(world, part).affine()],
    }
}

fn begin(
    world: &mut World,
    wardrobe: &mut Wardrobe,
    part: Entity,
    from: Handle<Mesh>,
    entity: Entity,
    kind: Kind,
) -> Option<Worn> {
    let binds = world.resource::<Assets<SkinnedMeshInverseBindposes>>();
    let matrices = matrices(world, binds, part);
    let mesh = world.resource::<Assets<Mesh>>().get(&from)?;
    let (scale, ..) = matrices.first()?.to_scale_rotation_translation();
    let is_form = world.get::<Shape>(part).is_some();
    let name = world.get::<Name>(entity).map_or("nameless", Name::as_str);
    let cut = match &kind {
        Kind::Cloth(cloth) => {
            Cut::new(mesh, cloth, scale, is_form).map(|(cut, mesh)| (cut, mesh, None))
        }
        Kind::Hair(hair) => {
            hair::cut(mesh, hair, scale).map(|(cut, mesh, afar)| (cut, mesh, Some(afar)))
        }
    };
    let (cut, mesh, afar) = cut
        .inspect_err(|reason| error_once!("{name} can't be cloth or hair: {reason}"))
        .ok()?;
    let of = world
        .get::<Inner>(entity)
        .and_then(|inner| inner.node?.model);
    let figure = of.and_then(|of| Some((of, world.resource::<Ids>().whole(of)?)));
    let goals = cut.goals(&matrices);
    let body = figure.map(|(id, figure)| pieces::body(world, id, figure, 1.0).pieces);
    let forms = body.into_iter().flatten().flat_map(|piece| {
        let bone = piece.bone;
        let forms = forms(&piece.form).unwrap_or_default().into_iter();
        forms.map(move |form| (bone, form))
    });
    // The forms are thicker than the body in places. Where the model has the points they are not to be in them.
    let body = forms.map(|(bone, form)| {
        let at = place(world, bone).to_isometry() * form.at;
        let free = goals
            .iter()
            .zip(&cut.rooms)
            .filter(|(_, room)| **room > 0.0);
        let depth = free.map(|(goal, _)| {
            let own = at.inverse() * *goal;
            own.distance(own.clamp(-form.half, form.half))
        });
        let mut depth: Vec<f32> = depth.collect();
        depth.sort_unstable_by(f32::total_cmp);
        // But for a few that no body is made thin for.
        let near = depth
            .get(depth.len() / 20)
            .map_or(f32::MAX, |near| near - kind.thick());
        let radius = (form.radius * kind.clothes())
            .min(near)
            .max(form.radius * 0.4);
        (bone, Form { radius, ..form })
    });
    let body = body.collect();

    wardrobe.count += 1;
    let slot = Slot {
        shape: Arc::new(cut.shape.clone()),
        count: wardrobe.count,
        part: Some(part),
    };
    let mut slots = wardrobe.slots.iter();
    let free = slots.position(|old| old.part.is_none() && old.shape == slot.shape);
    let slot = match free {
        Some(free) => {
            wardrobe.slots[free] = slot;
            free
        }
        None => {
            wardrobe.slots.push(slot);
            wardrobe.slots.len() - 1
        }
    };
    let skin = world.get::<SkinnedMesh>(part).cloned();
    let mut show = |mesh: Mesh| {
        let mesh = Mesh3d(world.resource_mut::<Assets<Mesh>>().add(mesh));
        let shown = (Shown, mesh, NoAutoAabb, Aabb::default(), ChildOf(part));
        world.spawn((shown, RenderLayers::none())).id()
    };
    let shown = show(mesh);
    let afar = afar.map(show);
    if let Some((afar, skin)) = afar.zip(skin) {
        world.entity_mut(afar).insert(skin);
    }
    Some(Worn {
        kind,
        from,
        around: cut.around(&goals),
        at: place(world, part).translation(),
        cut: Arc::new(cut),
        slot,
        shown,
        afar,
        seen: Seen::Own,
        top: figure.map_or(part, |(_, figure)| figure),
        body,
        last: None,
        shifted: Vec3::ZERO,
        is_far: false,
        is_awake: true,
        still: 0,
    })
}

/// A collider as boxes with round corners, or None if it is something else.
fn forms(collider: &Collider) -> Option<Vec<Form>> {
    fn add(shape: TypedShape, at: Isometry3d, all: &mut Vec<Form>) -> bool {
        let mut push = |at: Isometry3d, half: Vec3, radius: f32| {
            all.push(Form { at, half, radius });
            true
        };
        match shape {
            TypedShape::Ball(ball) => push(at, Vec3::ZERO, ball.radius),
            TypedShape::Cuboid(cuboid) => push(at, cuboid.half_extents, 0.0),
            TypedShape::Capsule(capsule) => {
                let [a, b] = [capsule.segment.a, capsule.segment.b];
                let turn = Quat::from_rotation_arc(Vec3::Y, (b - a).normalize_or(Vec3::Y));
                let middle = Isometry3d::new((a + b) / 2.0, turn);
                push(at * middle, Vec3::Y * a.distance(b) / 2.0, capsule.radius)
            }
            TypedShape::Cylinder(cylinder) => {
                // As round as it can be on a box.
                let round = cylinder.radius * 0.3;
                let wide = cylinder.radius - round;
                push(
                    at,
                    vec3(wide, (cylinder.half_height - round).max(0.0), wide),
                    round,
                )
            }
            TypedShape::Compound(compound) => compound.shapes().iter().all(|(own, shape)| {
                let own = Isometry3d::new(own.translation, own.rotation);
                add(shape.as_typed_shape(), at * own, all)
            }),
            _ => false,
        }
    }
    let mut all = Vec::new();
    add(
        collider.shape_scaled().as_typed_shape(),
        Isometry3d::IDENTITY,
        &mut all,
    )
    .then_some(all)
}

/// How far hair is turned with a head at once.
fn carries(from: Quat, to: Quat) -> Quat {
    let (axis, angle) = (to * from.inverse()).to_axis_angle();
    // The short way around.
    let angle = angle - if angle > PI { TAU } else { 0.0 };
    let lags = (angle * (1.0 - HAIR_TURNS)).clamp(-HAIR_LAGS, HAIR_LAGS);
    Quat::from_axis_angle(axis, angle - lags)
}

impl Worn {
    /// How the bone is turned that the first point goes with, from where the model has it.
    fn head(&self, matrices: &[Affine3A]) -> Quat {
        let bones = self.cut.bones.as_ref().and_then(|bones| bones.first());
        let head = bones.map_or(0, |(bones, _)| usize::from(bones[0]));
        let head = matrices.get(head).copied().unwrap_or_default();
        head.to_scale_rotation_translation().1
    }

    /// What the next tick is to do with it.
    fn work(
        &mut self,
        world: &World,
        space: &SpatialQuery,
        binds: &Assets<SkinnedMeshInverseBindposes>,
        part: Entity,
        forces: [Vec3; 2],
    ) -> Option<Went> {
        let [gravity, wind] = forces;
        let matrices = matrices(world, binds, part);
        let goals = self.cut.goals(&matrices);
        let top = place(world, self.top).affine();
        let shift = std::mem::take(&mut self.shifted);
        let last = self.last.take();
        let head = self.head(&matrices);
        let mut gains = Vec3::ZERO;
        let (start, carried, last) = match last {
            None => (Start::Anew, Pose::default(), None),
            // As a whole: first where the world went, and then where the figure did.
            Some(last) if last.top.translation.distance(top.translation) > LEAP => {
                let way = top * last.top.inverse();
                let (_, turn, _) = way.to_scale_rotation_translation();
                let at = way.transform_point3(shift);
                (Start::Goes, Pose { at, turn }, None)
            }
            Some(mut last) => {
                let turn = match self.kind {
                    Kind::Cloth(_) => Quat::IDENTITY,
                    Kind::Hair(_) => carries(last.head, head),
                };
                let middle = self.around.center();
                // Only what hair does about the head is turned with it, and not that both go somewhere.
                let goes = self.cut.around(&goals).center() - middle;
                let goes = goes / world.resource::<Time>().delta_secs();
                gains = goes - turn * goes;
                for goal in &mut last.goals {
                    *goal = middle + turn * (*goal - middle);
                }
                let at = middle + turn * (shift - middle);
                (Start::Goes, Pose { at, turn }, Some(last))
            }
        };
        self.around = self.cut.around(&goals);
        self.at = place(world, part).translation();

        let mut near: Vec<(Entity, Isometry3d)> = Vec::new();
        let mut blocks = Vec::new();
        let before = |entity: Entity, now: Isometry3d| {
            let mut near = last.iter().flat_map(|last| &last.near);
            near.find(|(other, _)| *other == entity)
                .map_or(now, |(_, at)| *at)
        };
        let mut add = |entity: Entity, forms: &[Form]| {
            let now = place(world, entity).to_isometry();
            let ends = [before(entity, now), now];
            near.push((entity, now));
            blocks.extend(forms.iter().map(|form| {
                let ends = ends.map(|end| {
                    let end = end * form.at;
                    Pose {
                        at: end.translation.into(),
                        turn: end.rotation,
                    }
                });
                Block::new(ends, form.half, form.radius)
            }));
        };
        for (bone, form) in &self.body {
            add(*bone, std::slice::from_ref(form));
        }
        let is_other = feet::others(world, self.top);
        let mut is_rough = false;
        let mut found = space.aabb_intersections_with_aabb(self.around);
        found.sort_unstable();
        for entity in found.into_iter().filter(|entity| is_other(*entity)) {
            let collider = world.get::<Collider>(entity);
            match collider.and_then(forms) {
                Some(forms) => add(entity, &forms),
                None => is_rough = true,
            }
        }

        let is_same = last.as_ref().is_some_and(|last| {
            shift == Vec3::ZERO && (&last.goals, &last.near, last.forces) == (&goals, &near, forces)
        });
        let known = last.as_ref().and_then(|last| last.ground.clone());
        let (from, old, ground) = match last {
            Some(last) => (Some(last.goals), last.old + 1, last.ground),
            None => (None, 0, None),
        };
        let middle = self.around.center();
        let wide = self.around.size().xz().max_element() / 2.0;
        let high = self.around.max.y - self.cut.reach;
        let is_there = |ground: &Ground| {
            let corner = middle - vec3(wide, 0.0, wide);
            old < LOOKS && (ground.corner - corner).xz().length() < ground.cell
        };
        let (ground, old) = match ground.filter(is_there) {
            _ if !is_rough => (None, 0),
            Some(ground) => (Some(ground), old),
            None => (Some(measure(world, space, middle.with_y(high), wide)), 0),
        };

        self.still = match is_same && ground == known {
            true => self.still + 1,
            false => 0,
        };
        if self.still > REST {
            self.last = Some(Last {
                goals,
                top,
                near,
                ground,
                forces,
                head,
                old,
            });
            return None;
        }

        let from = from.as_ref().unwrap_or(&goals);
        let both = from.iter().zip(&goals).zip(&self.cut.rooms);
        // One that hangs quite even would do so for ever, as nothing tells it to which side to fall.
        let uneven = |point: usize| match start {
            Start::Anew => (vec3(3.1, 5.3, 7.7) * (point + 1) as f32).map(f32::sin) * 0.001,
            _ => Vec3::ZERO,
        };
        let (pull, drag, tears, gravity) = match &self.kind {
            Kind::Cloth(cloth) => (0.0, AIR / cloth.weight, cloth.tears, gravity),
            // The style is how it hangs on an upright head already: only what is other than that moves it.
            Kind::Hair(hair) => (hair.pull(), HAIR_AIR, 0.0, gravity - head * gravity),
        };
        let went = Went {
            slot: self.slot,
            goals: both
                .enumerate()
                .map(|(point, ((from, to), room))| Goal {
                    from: *from,
                    to: if *room == Goal::NONE.room {
                        *to + uneven(point)
                    } else {
                        *to
                    },
                    room: *room,
                    pull,
                })
                .collect(),
            around: Around {
                start,
                carried,
                gains,
                gravity,
                wind,
                drag,
                calm: CALM,
                friction: FRICTION,
                thick: self.kind.thick(),
                apart: self.cut.apart,
                tears,
                blocks,
                ground: ground.clone(),
            },
        };
        self.last = Some(Last {
            goals,
            top,
            near,
            ground,
            forces,
            head,
            old,
        });
        Some(went)
    }
}

/// The heights of what is below, `wide` metres to each side.
fn measure(world: &World, space: &SpatialQuery, top: Vec3, wide: f32) -> Ground {
    const BELOW: f32 = 5.0;
    let corner = top - vec3(wide, 0.0, wide);
    let cell = 2.0 * wide / PATCH as f32;
    let all = SpatialQueryFilter::default();
    let heights = (0..PATCH * PATCH).map(|index| {
        let at = (uvec2((index % PATCH) as u32, (index / PATCH) as u32).as_vec2() + 0.5) * cell;
        let from = corner + vec3(at.x, 0.0, at.y);
        let hit = space.cast_ray_predicate(from, Dir3::NEG_Y, BELOW, true, &all, &|entity| {
            ground::stays(world, entity)
        });
        -hit.map_or(BELOW, |hit| hit.distance)
    });
    Ground {
        corner,
        cell,
        heights: heights.collect(),
    }
}

/// Of each frame: which of its meshes each one is seen as, and whether it is awake.
fn show(
    screen: Res<Screen>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut worn: Query<(Entity, &mut Worn, &GlobalTransform)>,
    looks: Query<Ref<MeshMaterial3d<StandardMaterial>>>,
    mut shown: Query<(&ViewVisibility, &mut Aabb), With<Shown>>,
    (mut materials, mut hairs): (
        ResMut<Assets<StandardMaterial>>,
        ResMut<Assets<HairMaterial>>,
    ),
    mut commands: Commands,
) {
    // Without an audience nothing sleeps: whoever takes a picture wants to see what the ticks before it led to.
    let watched = *screen != Screen::Headless;
    let active = cameras
        .iter()
        .filter(|(camera, _)| watched && camera.is_active);
    let eyes: Vec<Vec3> = active.map(|(_, place)| place.translation()).collect();
    for (part, mut worn, place) in &mut worn {
        // Between two ticks it goes along, as while a person moves it in the editor.
        let middle = worn.around.center() + place.translation() - worn.at;
        let far = eyes.iter().map(|eye| eye.distance(middle)).reduce(f32::min);
        let limit = worn.kind.far() * if worn.is_far { 0.9 } else { 1.0 };
        // With nobody there, the next one may look from anywhere.
        let is_far = far.map_or(limit == 0.0, |far| far > limit);
        let seen = match (&worn.kind, is_far) {
            (Kind::Hair(_), true) => Seen::Afar,
            (Kind::Hair(_), false) => Seen::Free,
            // It waits for its first tick to know where it is.
            (Kind::Cloth(_), false) if worn.last.is_some() => Seen::Free,
            (Kind::Cloth(_), _) => Seen::Own,
        };
        // The mesh is seen from the part, and so is what is around it.
        let inverse = place.affine().inverse();
        let axes = inverse.matrix3.abs();
        let around = Aabb {
            center: inverse.transform_point3a(middle.into()),
            half_extents: axes * Vec3A::from(worn.around.size() / 2.0),
        };
        for own in [Some(worn.shown), worn.afar].into_iter().flatten() {
            if let Ok((_, mut own)) = shown.get_mut(own) {
                *own = around;
            }
        }
        let is_seen = (shown.get(worn.shown)).is_ok_and(|(is_seen, _)| is_seen.get());
        let is_new = worn.seen != seen;
        let is_awake = !is_far && (eyes.is_empty() || is_seen || is_new || seen == Seen::Own);
        if (worn.is_far, worn.is_awake, worn.seen) != (is_far, is_awake, seen) {
            (worn.is_far, worn.is_awake, worn.seen) = (is_far, is_awake, seen);
        }
        if is_new {
            let all = [
                (Some(part), Seen::Own),
                (Some(worn.shown), Seen::Free),
                (worn.afar, Seen::Afar),
            ];
            for (own, when) in all {
                let Some(own) = own else {
                    continue;
                };
                match when == seen {
                    true => commands.entity(own).remove::<RenderLayers>(),
                    false => commands.entity(own).insert(RenderLayers::none()),
                };
            }
            match seen {
                Seen::Own => commands.entity(part).remove::<Draped>(),
                Seen::Free | Seen::Afar => commands.entity(part).insert(Draped),
            };
        }
        let Ok(look) = looks.get(part) else {
            continue;
        };
        if !look.is_changed() && !is_new {
            continue;
        }
        let Some(own) = materials.get(&look.0) else {
            continue;
        };
        match &worn.kind {
            Kind::Hair(hair) => {
                let look = MeshMaterial3d(hairs.add(hair::material(own, hair)));
                for shown in [Some(worn.shown), worn.afar].into_iter().flatten() {
                    commands.entity(shown).insert(look.clone());
                }
            }
            // Cloth is seen from both sides.
            Kind::Cloth(_) => {
                let both = StandardMaterial {
                    double_sided: true,
                    cull_mode: None,
                    ..own.clone()
                };
                let look = match own.double_sided {
                    true => look.0.clone(),
                    false => materials.add(both),
                };
                commands.entity(worn.shown).insert(MeshMaterial3d(look));
            }
        }
    }
}
