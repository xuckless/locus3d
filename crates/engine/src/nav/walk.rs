//! Characters that find their way by themselves. A `Navigator` says where to, and in each tick this works out a `Steer` for
//! its `Character`, the same that a player's input makes: along the way, around others, over links.
//!
//! What costs is worked out side by side from how all were at the beginning of the tick, so that neither the order nor the
//! number of cores changes anything. Ways are looked for a few in a tick, first who asked first.
//!
//! Places in its memory count from the middle of its navmesh, those of the `Navigator` and the `Route` in the world. So
//! nothing changes when the engine's zero moves.
//!
//! How one keeps to its way, slows down, keeps apart and gets out of the way is after DetourCrowd.cpp of
//! recastnavigation, by way of navmesh-rs 0.2.6 (src/crowd/phases.rs; https://github.com/Tavrin/navmesh-rs, zlib, and MIT or
//! Apache-2.0).

use avian3d::prelude::{
    Collider, ColliderOf, Gravity, PhysicsSystems, SimpleCollider, SpatialQuery,
};
use bevy::ecs::system::SystemState;
use bevy::prelude::*;
use bevy::tasks::{ComputeTaskPool, ParallelSliceMut};
use locus_protocol::Id;
use navmesh_rs::crowd::{
    LocalBoundary, ObstacleAvoidanceParams, ObstacleAvoidanceQuery, PathCorridor,
};
use navmesh_rs::detour::{
    NavMeshQuery, PolyRef, STRAIGHTPATH_END, STRAIGHTPATH_OFFMESH_CONNECTION, StraightPathPoint,
};
use navmesh_rs::{Error, Workspace};
use serde_json::{Value, json};

use super::{Allowed, Crossing, Made, NODES, Navmeshes};
use crate::cameras::place;
use crate::character::{self, Character, Drive, Stance, Steer};
use crate::ids::{Ids, SceneId};
use crate::mode::Game;
use crate::origin::Origin;
use crate::ragdoll::Fallen;
use crate::signal;

/// Ways looked for in one tick.
const SEARCHES: usize = 8;
/// The most polygons of a way.
const LONGEST: usize = 1024;
/// So many others it looks out for, the nearest.
const NEIGHBOURS: usize = 6;
/// The nearest walls.
const WALLS: usize = 8;
/// So many times its radius it looks for others.
const SIGHT: f32 = 12.0;
/// A goal that moved less than this is still the same. In metres.
const SAME: f32 = 0.5;
/// One that is pushed so far from where it arrived goes back. In metres.
const AWAY: f32 = 1.0;
/// Slower than this, in metres a second, one that has nowhere to go stands.
const STILL: f32 = 0.1;
/// Between a walker and one that stands, as it goes round. In metres.
const BESIDE: f32 = 0.05;
/// So near one that stands where nobody gets by, it waits. In metres.
const BEFORE: f32 = 0.3;
/// Ticks between two searches for one goal that moves.
pub const PATIENCE: u64 = 15;
/// Ticks between two looks for a shorter way nearby.
const TIDY: u64 = 30;
/// It is held up if it gets less than `LITTLE` metres farther in so many ticks.
const HELD: u64 = 120;
const LITTLE: f32 = 0.3;
/// So near the beginning of a link one stands in line for it. In metres.
const LINE: f32 = 1.5;
/// Between two who stand in line, more than they are wide.
const SPACE: f32 = 0.15;
/// So near the beginning of a link one begins to cross it. In metres.
const AT_LINK: f32 = 0.3;
/// Ticks between two who jump, for the first to land and go on.
const APART: u64 = 30;
/// Ticks after which one that has not got over a link tries it another way.
const TOO_LONG: u64 = 600;

/// Walks by itself: finds its way over a `Navmesh` that fits its size, and goes around others. It sets the `Steer` of its
/// `Character` while it has a goal. Its signals: "arrived"; "lost", when no way leads there and it stands as near as one
/// gets; "blocked", when something holds it up, and when it waits for one that stands, whom its `Route` names.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Character, Route, Track)]
pub struct Navigator {
    pub goal: Goal,
    /// From 0 to 1, how much of the speed of its `Character` it uses.
    pub speed: f32,
    /// It has arrived when it is so near, in metres. For an entity: from body to body.
    pub distance: f32,
}

#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum Goal {
    #[default]
    None,
    /// On the ground, in the world.
    Place(Vec3),
    /// The id of one that it follows wherever that goes.
    Entity(u64),
}

impl Default for Navigator {
    fn default() -> Self {
        Self {
            goal: Goal::None,
            speed: 1.0,
            distance: 0.3,
        }
    }
}

/// How a `Navigator` gets on. The engine writes it.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Route {
    pub state: RouteState,
    /// The place in the world that it walks to just now.
    pub next: Option<Vec3>,
    /// About how far it still has to go, in metres.
    pub metres: f32,
    /// The entity with the `NavLink` that it is on or waits at.
    pub link: Option<u64>,
    /// Who stands where it wants to go, or where there is no way round, so that it waits.
    pub blocked: Option<u64>,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum RouteState {
    /// Without a goal.
    #[default]
    Idle,
    /// It has no way yet.
    Seeking,
    Walking,
    /// Before a link that is a door, until nothing is in it.
    AtDoor,
    Crossing,
    Arrived,
    /// No way leads there.
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    NoGoal,
    NewGoal,
    /// There is a way, if only part of the way there.
    Way,
    NoWay,
    /// The end of the way, where the goal is.
    End,
    /// The end of a way that does not lead there.
    DeadEnd,
    Link,
    Door,
    Free,
    /// It is over the link, or has given it up.
    Over,
}

/// Every transition is a row here; what has none stays as it is.
fn next(state: RouteState, event: Step) -> RouteState {
    use RouteState::*;
    use Step::*;
    match (state, event) {
        (_, NoGoal) => Idle,
        (_, NewGoal) => Seeking,
        (Seeking | Lost, Way) => Walking,
        (Seeking | Walking, NoWay) => Lost,
        (Walking, End) => Arrived,
        (Walking, DeadEnd) => Lost,
        (Walking, Link) => Crossing,
        (Walking, Door) => AtDoor,
        (AtDoor, Free) => Crossing,
        (AtDoor | Crossing, Over) => Walking,
        (state, _) => state,
    }
}

/// What a navigator remembers from tick to tick. It follows from the scene and the ticks, and is in no file.
#[derive(Component, Default)]
struct Track {
    memory: Option<Box<Memory>>,
    /// The first tick that it was there.
    since: Option<u64>,
}

struct Memory {
    mesh: Id,
    /// Of the navmesh and the rules, for which the way was found.
    version: [u64; 2],
    corridor: PathCorridor,
    walls: LocalBoundary,
    /// The goal that the way leads to, or as near as it gets.
    goal: Vec3,
    /// Whether it leads there.
    leads: bool,
    /// The tick since which it wants another way.
    asks: Option<u64>,
    /// That of the last search.
    found: u64,
    /// The velocity that it would have if it was alone.
    wanted: Vec3,
    /// Where it was when it last got on, and when.
    mark: (Vec3, u64),
    link: Option<OnLink>,
    waits: Option<Wait>,
}

/// A place in the line for a link. There is one line for both ends, as two could meet on the way.
#[derive(Clone, Copy)]
struct Wait {
    link: Id,
    /// It comes from the end that the `NavLink` leads to.
    back: bool,
    since: u64,
}

/// A link that is being crossed.
#[derive(Clone, Copy)]
struct OnLink {
    id: Id,
    by: Crossing,
    back: bool,
    from: Vec3,
    to: Vec3,
    since: u64,
}

/// A character as the others see it, at the beginning of the tick.
#[derive(Clone, Copy)]
struct Body {
    id: Id,
    entity: Entity,
    feet: Vec3,
    velocity: Vec3,
    wanted: Vec3,
    radius: f32,
    height: f32,
    speed: f32,
    stands: bool,
    /// It stays where it is: others go round it, as it does not make room.
    still: bool,
    /// The goal at which it has arrived.
    rests: Option<Vec3>,
    waits: Option<Wait>,
    crosses: Option<(Wait, Crossing)>,
}

impl Body {
    /// Whether another who comes from an end of a link, in line for it or not yet, lets this one go first.
    fn goes_before(&self, link: Id, back: bool, other: Option<(u64, Id)>, now: u64) -> bool {
        self.crosses.is_some_and(|(on, by)| {
            let leaps = by == Crossing::Jump && now < on.since + APART;
            on.link == link && (on.back != back || leaps)
        }) || self.waits.is_some_and(|waits| {
            waits.link == link && other.is_none_or(|other| (waits.since, self.id) < other)
        })
    }
}

/// A navigator in this tick.
struct Job {
    /// Its place among the bodies.
    body: usize,
    navigator: Navigator,
    route: Route,
    memory: Option<Box<Memory>>,
    /// Where it wants to go, and how near.
    goal: Option<(Vec3, f32)>,
    /// The place that it walks to now, as its navmesh counts.
    next: Option<Vec3>,
    /// What is to be added to the places of its navmesh, for them to be the engine's.
    offset: Vec3,
    /// Whether ground may be on its way that is not there yet, as when it came with its cell just now.
    may_wait: bool,
    /// To be emitted.
    tells: Vec<&'static str>,
    velocity: Vec3,
    steer: Order,
}

/// What its Steer gets.
#[derive(Clone, Copy, PartialEq)]
enum Order {
    /// Another may set it.
    Free,
    Go,
    /// It is the first in a line: straight on, as the others stand.
    First,
    /// With exactly this velocity.
    Push,
    Leap,
}

/// Lists used again in each tick.
#[derive(Resource, Default)]
struct Crowd {
    bodies: Vec<Body>,
    /// The places of the bodies in that list, by their X.
    by_x: Vec<(f32, usize)>,
    jobs: Vec<Job>,
}

pub fn check_navigator(navigator: &mut Navigator) -> Result<(), String> {
    ((0.0..=1.0).contains(&navigator.speed) && navigator.distance >= 0.0)
        .then_some(())
        .ok_or("speed is from 0 to 1, and distance not below zero".into())
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Crowd>().add_systems(
        FixedPostUpdate,
        lead.before(character::crouch).before(PhysicsSystems::First),
    );
}

/// A game begins: what they remember is of the last one.
pub fn begin(world: &mut World) {
    for mut track in world.query::<&mut Track>().iter_mut(world) {
        *track = default();
    }
}

fn lead(world: &mut World, space: &mut SystemState<SpatialQuery>) {
    let mut navigators = world.query_filtered::<(), With<Navigator>>();
    if navigators.iter(world).next().is_none() {
        return;
    }
    world.resource_scope(|world, mut crowd: Mut<Crowd>| {
        world.resource_scope(|world, all: Mut<Navmeshes>| {
            let now = world.resource::<Game>().tick();
            let crowd = &mut *crowd;
            let zero = &Origin(world.resource::<Origin>().0);
            gather(world, crowd, &all, zero);
            let bodies = &crowd.bodies;
            (crowd.jobs).par_splat_map_mut(ComputeTaskPool::get(), None, |_, jobs| {
                for job in jobs {
                    prepare(job, bodies, &all, zero, now);
                }
            });
            search(&mut crowd.jobs, &crowd.bodies, &all, now);
            let (bodies, by_x) = (&crowd.bodies, &crowd.by_x);
            (crowd.jobs).par_splat_map_mut(ComputeTaskPool::get(), None, |_, jobs| {
                if let Some(mut mind) = Mind::new(&all) {
                    for job in jobs {
                        mind.think(job, bodies, by_x, now);
                    }
                }
            });
            for job in crowd.jobs.drain(..) {
                let body = &crowd.bodies[job.body];
                carry_out(world, space, body, job, now);
            }
        });
    });
}

/// Sees who is there, the lowest id first.
fn gather(world: &mut World, crowd: &mut Crowd, all: &Navmeshes, zero: &Origin) {
    let Crowd { bodies, by_x, jobs } = crowd;
    bodies.clear();
    let mut characters = world.query_filtered::<(
        &SceneId,
        Entity,
        &Character,
        &Stance,
        &Collider,
        Option<&Track>,
        Option<&Route>,
    ), Without<Fallen>>();
    for (id, entity, character, stance, collider, track, route) in characters.iter(world) {
        let form = collider.aabb(Vec3::ZERO, Quat::IDENTITY, 0.0);
        let memory = track.and_then(|track| track.memory.as_ref());
        let state = route.map(|route| route.state);
        let in_state = |states: &[RouteState]| {
            memory.filter(|_| state.is_some_and(|state| states.contains(&state)))
        };
        let walks = in_state(&[RouteState::Walking, RouteState::AtDoor]);
        let link = in_state(&[RouteState::Crossing]).and_then(|memory| memory.link);
        bodies.push(Body {
            id: id.0,
            entity,
            feet: place(world, entity).translation() + Vec3::Y * form.min.y,
            velocity: stance.velocity.with_y(0.0),
            wanted: memory.map_or(Vec3::ZERO, |memory| memory.wanted),
            radius: form.size().xz().max_element() / 2.0,
            height: form.size().y,
            speed: match stance.crouching {
                true => character.crouch_speed,
                false => character.speed,
            },
            stands: stance.ground.is_some(),
            still: stance.velocity.with_y(0.0).length() < STILL
                && route.is_none_or(|route| {
                    use RouteState::*;
                    matches!(route.state, Idle | Arrived | Lost) || route.blocked.is_some()
                }),
            rests: in_state(&[RouteState::Arrived]).and_then(|memory| {
                let made = all.all.get(&memory.mesh)?;
                Some(memory.goal + made.offset(zero))
            }),
            waits: walks.and_then(|memory| memory.waits),
            crosses: link.map(|link| {
                let OnLink {
                    id, back, since, ..
                } = link;
                let on = Wait {
                    link: id,
                    back,
                    since,
                };
                (on, link.by)
            }),
        });
    }
    bodies.sort_unstable_by_key(|body| body.id);
    by_x.clear();
    by_x.extend((bodies.iter().enumerate()).map(|(at, body)| (body.feet.x, at)));
    by_x.sort_unstable_by(|(a, i), (b, j)| a.total_cmp(b).then(i.cmp(j)));

    for (at, body) in bodies.iter().enumerate() {
        let Some(navigator) = world.get::<Navigator>(body.entity).cloned() else {
            continue;
        };
        let goal = match navigator.goal {
            Goal::None => None,
            Goal::Place(place) => Some((place - zero.0, navigator.distance)),
            Goal::Entity(id) => {
                let known = bodies.binary_search_by_key(&Id(id), |body| body.id);
                match known {
                    Ok(at) => {
                        let other = &bodies[at];
                        let near = navigator.distance + other.radius + body.radius;
                        Some((other.feet, near))
                    }
                    // Not a character: its own place will do.
                    Err(_) => world.resource::<Ids>().get(Id(id)).map(|entity| {
                        let at = place(world, entity).translation();
                        (at, navigator.distance + body.radius)
                    }),
                }
            }
        };
        let route = world.get::<Route>(body.entity).cloned().unwrap_or_default();
        let now = world.resource::<Game>().tick();
        let (since, memory) = match world.get_mut::<Track>(body.entity) {
            Some(mut track) => (*track.since.get_or_insert(now), track.memory.take()),
            None => (now, None),
        };
        jobs.push(Job {
            may_wait: now < since + 2 || all.is_going_on(),
            body: at,
            goal: goal.filter(|(place, _)| place.is_finite()),
            next: None,
            offset: Vec3::ZERO,
            navigator,
            route,
            memory,
            tells: Vec::new(),
            velocity: Vec3::ZERO,
            steer: Order::Go,
        });
    }
}

impl Navmeshes {
    /// The navmesh for a walker of this size: the narrowest that it fits, or else the widest.
    fn fitting(&self, body: &Body, zero: &Origin) -> Option<(Id, &Made)> {
        /// Forms are told apart by no less.
        const FINE: f32 = 0.01;
        let there = (self.all.iter())
            .filter(|(_, made)| self.near(made, body.feet - made.offset(zero)).is_some());
        let order = |(id, made): &(&Id, &Made)| {
            let navmesh = &made.plan.navmesh;
            let fits = navmesh.radius + FINE >= body.radius && navmesh.height + FINE >= body.height;
            let radius = if fits {
                navmesh.radius
            } else {
                -navmesh.radius
            };
            (!fits, (radius * 1000.0) as i64, **id)
        };
        there.min_by_key(order).map(|(id, made)| (*id, made))
    }

    fn version(&self, made: &Made) -> [u64; 2] {
        [made.version, self.rules.version]
    }
}

impl Body {
    fn seen_from(self, offset: Vec3) -> Self {
        Self {
            feet: self.feet - offset,
            rests: self.rests.map(|at| at - offset),
            ..self
        }
    }
}

impl Job {
    /// Its own body, and where it wants to go and how near, as its navmesh counts.
    fn body(&self, bodies: &[Body]) -> Body {
        bodies[self.body].seen_from(self.offset)
    }
    fn goal(&self) -> Option<(Vec3, f32)> {
        self.goal.map(|(place, near)| (place - self.offset, near))
    }

    fn on(&mut self, event: Step) {
        let before = self.route.state;
        self.route.state = next(before, event);
        let signal = match self.route.state {
            RouteState::Arrived => "arrived",
            RouteState::Lost => "lost",
            _ => return,
        };
        if before != self.route.state {
            self.tells.push(signal);
        }
    }
}

/// Decides whether it needs another way.
fn prepare(job: &mut Job, bodies: &[Body], all: &Navmeshes, zero: &Origin, now: u64) {
    use RouteState::*;
    let known = |memory: &Memory| Some((memory.mesh, all.all.get(&memory.mesh)?));
    let made = job.memory.as_deref().and_then(known);
    job.offset = made.map_or(Vec3::ZERO, |(_, made)| made.offset(zero));
    let Some((goal, _)) = job.goal() else {
        if job.route.state == Idle {
            job.steer = Order::Free;
        }
        job.on(Step::NoGoal);
        job.memory = None;
        return;
    };
    if let Some(memory) = &mut job.memory
        && let Some(link) = memory.link
    {
        let is_open = (all.rules.links.iter()).any(|rule| rule.id == link.id && rule.open);
        if job.route.state == Crossing || (is_open && memory.goal.distance(goal) <= SAME) {
            return;
        }
        memory.link = None;
        memory.asks = Some(now);
        job.on(Step::NewGoal);
    }
    let body = job.body(bodies);
    let on_it = made.filter(|(_, made)| !body.stands || all.near(made, body.feet).is_some());
    let fitting = || all.fitting(&bodies[job.body], zero);
    let Some((mesh, made)) = on_it.or_else(fitting) else {
        // It may come down on one.
        if !body.stands {
            return;
        }
        if job.route.state == Idle {
            job.on(Step::NewGoal);
        }
        if !job.may_wait {
            job.on(Step::NoWay);
        }
        job.memory = None;
        return;
    };
    job.offset = made.offset(zero);
    let body = job.body(bodies);
    let (goal, near) = job.goal().expect("asked above");
    let version = all.version(made);
    if !(job.memory.as_ref()).is_some_and(|memory| memory.mesh == mesh) {
        let mut space = Workspace::new();
        let made = PathCorridor::new(&mut space, LONGEST).and_then(|corridor| {
            Ok(Memory {
                mesh,
                version,
                corridor,
                walls: LocalBoundary::new(&mut space)?,
                goal,
                leads: false,
                asks: Some(now),
                found: 0,
                wanted: Vec3::ZERO,
                mark: (body.feet, now),
                link: None,
                waits: None,
            })
        });
        job.memory = made.ok().map(Box::new);
        // One that comes back with its cell stands where it was. It does not say again what it has said.
        let is_there = body.feet.xz().distance(goal.xz()) <= near + AWAY;
        match job.route.state {
            Lost => {}
            Arrived if is_there => {}
            _ => job.on(Step::NewGoal),
        }
    }
    let Some(memory) = &mut job.memory else {
        return;
    };
    let moved = memory.goal.distance(goal);
    if memory.version != version {
        memory.version = version;
        memory.asks.get_or_insert(now);
    }
    let gone = moved > SAME && now >= memory.found + PATIENCE;
    let pushed = body.feet.distance(memory.mark.0) > AWAY;
    let again = match job.route.state {
        Idle => true,
        Arrived => gone || pushed,
        Lost => gone,
        _ => false,
    };
    if gone || again {
        memory.asks.get_or_insert(now);
    }
    if again {
        job.on(Step::NewGoal);
    }
}

/// Finds ways for those that have waited longest.
fn search(jobs: &mut [Job], bodies: &[Body], all: &Navmeshes, now: u64) {
    let mut asking: Vec<(u64, usize)> = (jobs.iter().enumerate())
        .filter_map(|(at, job)| Some((job.memory.as_ref()?.asks?, at)))
        .collect();
    asking.sort_unstable();
    asking.truncate(SEARCHES);
    asking.sort_unstable_by_key(|(_, at)| *at);
    let mut chosen = asking.iter().map(|(_, at)| *at).peekable();
    let mut jobs: Vec<&mut Job> = (jobs.iter_mut().enumerate())
        .filter(|(at, _)| chosen.next_if_eq(at).is_some())
        .map(|(_, job)| job)
        .collect();
    jobs.par_chunk_map_mut(ComputeTaskPool::get(), 1, |_, jobs| {
        let job = &mut *jobs[0];
        let (body, goal) = (job.body(bodies), job.goal());
        let (Some(memory), Some((goal, _))) = (&mut job.memory, goal) else {
            return;
        };
        memory.asks = None;
        memory.found = now;
        memory.goal = goal;
        let found = find(memory, all, body.feet, goal).unwrap_or(false);
        // One that stands as near as it gets does not set out for that again.
        let helps = found && (memory.leads || job.route.state != RouteState::Lost);
        match (helps, job.may_wait) {
            (true, _) => job.on(Step::Way),
            (false, true) => memory.asks = Some(now),
            (false, false) => job.on(Step::NoWay),
        }
    });
}

/// Puts a way to the goal, or as near as one gets, into its memory. Whether it leads anywhere.
fn find(memory: &mut Memory, all: &Navmeshes, feet: Vec3, goal: Vec3) -> Result<bool, Error> {
    let Some(made) = all.all.get(&memory.mesh) else {
        return Ok(false);
    };
    let (Some((start, from)), Some((end, to))) = (all.near(made, feet), all.near(made, goal))
    else {
        return Ok(false);
    };
    let mut query = NavMeshQuery::new(&made.nav, NODES)?;
    let allowed = Allowed(&all.rules, &made.nav);
    let mut way = Vec::new();
    let (at, target) = (from.into(), to.into());
    query.find_path(start, end, &at, &target, &allowed, &mut way, LONGEST)?;
    let last = *way.last().ok_or(Error::Failed)?;
    memory.leads = last == end;
    let target = match memory.leads {
        true => target,
        false => query.closest_point_on_poly(last, &target)?.0,
    };
    memory.corridor.reset(start, at)?;
    memory.corridor.set_corridor(target, &way)?;
    memory.walls.reset();
    Ok(true)
}

/// What one core needs to think for walkers one after the other.
struct Mind<'a> {
    all: &'a Navmeshes,
    space: Workspace,
    avoidance: ObstacleAvoidanceQuery,
    how: ObstacleAvoidanceParams,
    corners: Vec<StraightPathPoint>,
    /// By the square of how far they are, and their place in the list.
    seen: Vec<(f32, usize)>,
    /// The nearest of them, as the navmesh counts.
    near: Vec<(f32, Body)>,
}

impl<'a> Mind<'a> {
    fn new(all: &'a Navmeshes) -> Option<Self> {
        let mut space = Workspace::new();
        Some(Self {
            avoidance: ObstacleAvoidanceQuery::new(&mut space, NEIGHBOURS, WALLS).ok()?,
            how: ObstacleAvoidanceParams::quality(2).ok()?,
            all,
            space,
            corners: Vec::new(),
            seen: Vec::new(),
            near: Vec::new(),
        })
    }

    fn think(&mut self, job: &mut Job, bodies: &[Body], by_x: &[(f32, usize)], now: u64) {
        // Who was thought for before hangs on the count of threads: nothing of that one may be left.
        self.corners.clear();
        self.seen.clear();
        self.near.clear();
        let body = job.body(bodies);
        let Some(mut memory) = job.memory.take() else {
            return;
        };
        let waited = job.route.blocked.take();
        // One that comes down from a link walks on in this very tick.
        if matches!(job.route.state, RouteState::Walking | RouteState::Crossing) {
            self.see(job, bodies, by_x);
        }
        let wanted = match job.route.state {
            RouteState::Walking => self.walk(job, &mut memory, &body, bodies, now),
            RouteState::Crossing => cross(job, &mut memory, &body, now),
            _ => Ok(Vec3::ZERO),
        };
        // It has lost the ground of its way.
        let wanted = wanted.unwrap_or_else(|_| {
            memory.asks.get_or_insert(now);
            Vec3::ZERO
        });
        memory.wanted = wanted;
        if waited.is_none() && job.route.blocked.is_some() {
            job.tells.push("blocked");
        }
        if job.route.state == RouteState::Walking && body.stands && job.steer == Order::Go {
            job.velocity = self.avoid(&memory, &body, wanted).unwrap_or(wanted);
        } else {
            job.velocity = wanted;
        }
        if !matches!(job.route.state, RouteState::Walking | RouteState::Crossing) {
            job.route.next = None;
            job.route.metres = 0.0;
        } else if let (Some(next), Some(made)) = (job.next, self.all.all.get(&memory.mesh)) {
            job.route.next = Some((made.plan.middle + next.as_dvec3()).as_vec3());
        }
        job.memory = Some(memory);
    }

    /// Finds the nearest others, once for each walker.
    fn see(&mut self, job: &Job, bodies: &[Body], by_x: &[(f32, usize)]) {
        let own = job.body;
        let body = &bodies[own];
        let range = body.radius * SIGHT;
        let from = by_x.partition_point(|(x, _)| *x < body.feet.x - range);
        for (x, at) in &by_x[from..] {
            if *x > body.feet.x + range {
                break;
            }
            let other = &bodies[*at];
            let far = other.feet.xz().distance_squared(body.feet.xz());
            let beside = (other.feet.y - body.feet.y).abs() < body.height.max(other.height);
            if *at != own && beside && far < range * range {
                self.seen.push((far, *at));
            }
        }
        let order = |a: &(f32, usize), b: &(f32, usize)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1));
        self.seen.sort_unstable_by(order);
        self.seen.truncate(NEIGHBOURS);
        let near = self.seen.iter();
        let near = near.map(|(far, at)| (*far, bodies[*at].seen_from(job.offset)));
        self.near.extend(near);
    }

    /// Keeps to the way. Gives the velocity that leads along it.
    fn walk(
        &mut self,
        job: &mut Job,
        memory: &mut Memory,
        body: &Body,
        bodies: &[Body],
        now: u64,
    ) -> Result<Vec3, Error> {
        let made = self.all.all.get(&memory.mesh).ok_or(Error::InvalidRef)?;
        let allowed = Allowed(&self.all.rules, &made.nav);
        let mut query = NavMeshQuery::new(&made.nav, 64)?;
        let (goal, near) = job.goal().ok_or(Error::Failed)?;
        if !memory.corridor.is_valid(10, &query, &allowed) {
            return Err(Error::InvalidRef);
        }
        memory
            .corridor
            .move_position(body.feet.into(), &mut query, &allowed)?;
        let at = Vec3::from(memory.corridor.position());
        // Something has moved it away, as a fall does. Beside the ground, on an edge, it only has to go back.
        let away = at - body.feet;
        if away.xz().length() > made.plan.navmesh.radius * 2.0 + 1.0 || away.y.abs() > body.height {
            return Err(Error::InvalidRef);
        }
        if memory.leads && memory.goal != goal && memory.goal.distance(goal) <= SAME * 4.0 {
            (memory.corridor).move_target_position(goal.into(), &mut query, &allowed)?;
            if Vec3::from(memory.corridor.target())
                .xz()
                .distance(goal.xz())
                < SAME
            {
                memory.goal = goal;
            }
        }
        if (now + body.id.0).is_multiple_of(TIDY) {
            memory.corridor.optimize_topology(&mut query, &allowed)?;
        }
        memory.corridor.find_corners(&query, &mut self.corners, 4)?;
        if let Some(ahead) = self.corners.get(1).or(self.corners.first()) {
            let sight = body.radius * 30.0;
            (memory.corridor).optimize_visibility(ahead.pos, sight, &mut query, &allowed)?;
        }

        let target = Vec3::from(memory.corridor.target());
        let ends = self
            .corners
            .last()
            .is_none_or(|last| last.flags & STRAIGHTPATH_END != 0);
        let places = self.corners.iter().map(|corner| Vec3::from(corner.pos));
        let mut metres = 0.0;
        let mut from = at;
        for place in places.chain((!ends).then_some(target)) {
            metres += from.distance(place);
            from = place;
        }
        job.route.metres = metres;
        let next = self.corners.first();
        job.next = next.map(|corner| corner.pos.into());

        // Where all want to the same place, they stand around the first.
        let rests_beside = self.near.iter().any(|(far, other)| {
            let touches = far.sqrt() < (other.radius + body.radius) * 1.8;
            // One that it follows is no reason to stop sooner.
            touches
                && job.navigator.goal != Goal::Entity(other.id.0)
                && other.rests.is_some_and(|rests| rests.distance(goal) < SAME)
        });
        let level = (goal.y - body.feet.y).abs() < body.height;
        let there = memory.leads && level && body.feet.xz().distance(goal.xz()) <= near;
        if there || (memory.leads && rests_beside) {
            memory.mark = (body.feet, now);
            job.on(Step::End);
            return Ok(Vec3::ZERO);
        }
        if ends && metres < near.max(0.05) {
            memory.mark = (body.feet, now);
            job.on(if memory.leads {
                Step::End
            } else {
                Step::DeadEnd
            });
            return Ok(Vec3::ZERO);
        }

        let (mark, since) = memory.mark;
        if body.feet.distance(mark) > LITTLE {
            memory.mark = (body.feet, now);
        } else if now >= since + HELD {
            memory.mark = (body.feet, now);
            memory.asks.get_or_insert(now);
            job.tells.push("blocked");
        }

        let speed = body.speed * job.navigator.speed;
        let slow = body.radius * 2.0;
        let mut part = match ends {
            true => (metres / slow).min(1.0),
            false => 1.0,
        };
        let mut waits = None;
        if let [corner] = self.corners[..]
            && corner.flags & STRAIGHTPATH_OFFMESH_CONNECTION != 0
        {
            let far = Vec3::from(corner.pos).xz().distance(body.feet.xz());
            let (tile, _) = made.nav.tile_and_poly_by_ref(corner.r#ref)?;
            let link = allowed.link(corner.r#ref, tile);
            let ends = made.nav.off_mesh_connection_by_ref(corner.r#ref);
            let ends = ends.ok_or(Error::InvalidRef)?.pos;
            let [a, b] = [0, 3].map(|end| Vec3::from_slice(&ends[end..]));
            let back = b.distance(corner.pos.into()) < a.distance(corner.pos.into());
            let beyond = if back { a } else { b };
            waits = (memory.waits)
                .filter(|waits| (waits.link, waits.back) == (link.id, back))
                .or((far < LINE).then_some(Wait {
                    link: link.id,
                    back,
                    since: now,
                }));
            let own = waits.map(|waits| (waits.since, body.id));
            let before =
                |other: &&Body| other.id != body.id && other.goes_before(link.id, back, own, now);
            let before = bodies.iter().filter(before).count();
            if before > 0 {
                let room = before as f32 * (body.radius * 2.0 + SPACE);
                part = ((far - room) / slow).clamp(0.0, 1.0);
                memory.mark = (body.feet, now);
            } else if far < AT_LINK && body.stands {
                // Nobody jumps onto another.
                let lands_on = |other: &Body| {
                    let far = other.seen_from(job.offset).feet.xz().distance(beyond.xz());
                    other.id != body.id && other.stands && far < other.radius + body.radius
                };
                if link.by == Crossing::Jump && bodies.iter().any(lands_on) {
                    memory.waits = waits;
                    return Ok(Vec3::ZERO);
                }
                memory.waits = waits;
                return self.enter(job, memory, &query, corner.r#ref, back, now);
            } else if waits.is_some() {
                memory.waits = waits;
                job.steer = Order::First;
                let ahead = Vec3::from(corner.pos) - body.feet;
                return Ok(ahead.with_y(0.0).normalize_or_zero() * speed);
            }
        }
        memory.waits = waits;
        if part == 0.0 {
            return Ok(Vec3::ZERO);
        }
        let Some(first) = self.corners.first() else {
            return Ok(Vec3::ZERO);
        };
        let to = |corner: &StraightPathPoint| (Vec3::from(corner.pos) - body.feet).with_y(0.0);
        let mut ahead = to(first);
        // With others around it cuts corners, from which they can be seen sooner.
        if let (Some(second), false) = (self.corners.get(1), self.near.is_empty()) {
            ahead -= to(second).normalize_or_zero() * ahead.length() * 0.5;
        }
        let mut wanted = ahead.normalize_or_zero() * speed * part;
        if !self.near.is_empty() {
            wanted = self.keep_apart(body, wanted, speed);
            wanted = match self.round(job, body, made, wanted) {
                Ok(velocity) => velocity,
                Err(who) => {
                    job.route.blocked = Some(who.0);
                    memory.mark = (body.feet, now);
                    Vec3::ZERO
                }
            };
            let moved = Vec3::from(memory.walls.center()).distance_squared(at);
            let range = body.radius * SIGHT / 2.0;
            // Before the first time its middle is as far away as numbers go.
            let stale = moved >= (range / 4.0) * (range / 4.0);
            if stale || !memory.walls.is_valid(&query, &allowed) {
                let first = memory.corridor.first_poly();
                (memory.walls).update(first, at.into(), range, &mut query, &allowed)?;
            }
        }
        Ok(wanted)
    }

    /// Past one that stands in the way: along the tangent, on the side where there is ground. The id of that one if it
    /// can't get by and is at it.
    fn round(&self, job: &Job, body: &Body, made: &Made, wanted: Vec3) -> Result<Vec3, Id> {
        let way = wanted.normalize_or_zero();
        let to_next = job
            .next
            .map_or(0.0, |next| next.xz().distance(body.feet.xz()));
        let goal = job.goal().map_or(body.feet, |(goal, _)| goal);
        let near = job.goal().map_or(0.0, |(_, near)| near);
        // One that it follows, or that has arrived where it goes, is not in the way.
        let stands = |other: &Body| {
            other.still
                && job.navigator.goal != Goal::Entity(other.id.0)
                && other.rests.is_none_or(|rests| rests.distance(goal) >= SAME)
        };
        let clear = |other: &Body| other.radius + body.radius + BESIDE;
        let in_the_way = self.near.iter().find(|(_, other)| {
            let to = (other.feet - body.feet).with_y(0.0);
            let along = to.dot(way);
            let beside = to.cross(way).y.abs();
            stands(other) && along > 0.0 && along < to_next + clear(other) && beside < clear(other)
        });
        let Some((_, other)) = in_the_way else {
            return Ok(wanted);
        };
        let to = (other.feet - body.feet).with_y(0.0);
        let far = to.length();
        let toward = to.normalize_or(way);
        let left = Vec3::new(toward.z, 0.0, -toward.x);
        // The side that it is on already, and the left one when it comes straight at it.
        let first = if way.dot(left) < -0.01 { -1.0 } else { 1.0 };
        let room = |side: &f32| {
            let beside = other.feet + left * *side * clear(other);
            let free = |third: &(f32, Body)| {
                let third = &third.1;
                third.id == other.id
                    || !stands(third)
                    || third.feet.xz().distance(beside.xz()) >= clear(third)
            };
            let ground = self.all.near(made, beside);
            ground.is_some_and(|(_, on)| Vec3::from(on).xz().distance(beside.xz()) < BESIDE)
                && self.near.iter().all(free)
        };
        // Where the goal is taken, going round leads nowhere.
        let taken = goal.xz().distance(other.feet.xz()) + near < other.radius + body.radius;
        match [first, -first].into_iter().find(room) {
            Some(side) if !taken => {
                // At least a quarter turn when they touch.
                let turn = (clear(other) / far.max(clear(other))).asin();
                Ok(Quat::from_rotation_y(side * turn) * toward * wanted.length())
            }
            _ if far < clear(other) + BEFORE => Err(other.id),
            _ => Ok(wanted),
        }
    }

    /// At the beginning of a link.
    fn enter(
        &self,
        job: &mut Job,
        memory: &mut Memory,
        query: &NavMeshQuery,
        polygon: PolyRef,
        back: bool,
        now: u64,
    ) -> Result<Vec3, Error> {
        let allowed = Allowed(&self.all.rules, query.nav());
        let (tile, _) = query.nav().tile_and_poly_by_ref(polygon)?;
        let link = allowed.link(polygon, tile);
        let (from, to, _) = (memory.corridor).move_over_offmesh_connection(polygon, query)?;
        memory.link = Some(OnLink {
            id: link.id,
            by: link.by,
            back,
            from: from.into(),
            to: to.into(),
            since: now,
        });
        job.on(match link.by {
            Crossing::Door => Step::Door,
            Crossing::Walk | Crossing::Jump => Step::Link,
        });
        Ok(Vec3::ZERO)
    }

    fn keep_apart(&self, body: &Body, wanted: Vec3, speed: f32) -> Vec3 {
        const WEIGHT: f32 = 2.0;
        let range = body.radius * SIGHT;
        let away = self
            .near
            .iter()
            .filter(|(far, other)| !other.still && *far > 1e-5)
            .map(|(far, other)| {
                let part = 1.0 - far / (range * range);
                (body.feet - other.feet).with_y(0.0) * WEIGHT * part / far.sqrt()
            });
        let wanted = wanted + away.sum::<Vec3>() / self.near.len() as f32;
        wanted.clamp_length_max(speed)
    }

    /// The velocity nearest to the wanted one that runs into nobody.
    fn avoid(&mut self, memory: &Memory, body: &Body, wanted: Vec3) -> Result<Vec3, Error> {
        // Those that stand are gone round, not sampled for: among walls that leaves nothing but to crawl.
        let moving = || self.near.iter().filter(|(_, other)| !other.still);
        if moving().next().is_none() || wanted == Vec3::ZERO {
            return Ok(wanted);
        }
        self.avoidance.reset();
        for (_, other) in moving() {
            (self.avoidance).add_circle(
                other.feet.into(),
                other.radius,
                other.velocity.into(),
                other.wanted.into(),
            )?;
        }
        for (_, [ax, ay, az, bx, by, bz]) in memory.walls.segments() {
            let (a, b) = (vec3(*ax, *ay, *az), vec3(*bx, *by, *bz));
            let (along, to) = (b - a, a - body.feet);
            // Those that face it.
            if along.x * to.z - along.z * to.x >= 0.0 {
                self.avoidance.add_segment(a.into(), b.into())?;
            }
        }
        let (velocity, _) = self.avoidance.sample_velocity_adaptive(
            &mut self.space,
            body.feet.into(),
            body.radius,
            wanted.length(),
            body.velocity.into(),
            wanted.into(),
            &self.how,
        )?;
        Ok(velocity.into())
    }
}

/// One tick on a link.
fn cross(job: &mut Job, memory: &mut Memory, body: &Body, now: u64) -> Result<Vec3, Error> {
    let link = memory.link.ok_or(Error::Failed)?;
    let left = link.to - body.feet;
    let speed = body.speed * job.navigator.speed.max(0.1);
    let ticks = now - link.since;
    job.next = Some(link.to);
    let over = left.xz().length() < body.radius.max(0.2) && left.y.abs() < body.height / 2.0;
    let leaps = link.by == Crossing::Jump;
    // In the first ticks of a jump it still stands.
    if body.stands && (over || ticks > TOO_LONG || (leaps && ticks > 10)) {
        memory.link = None;
        memory.mark = (body.feet, now);
        job.on(Step::Over);
        if !over {
            memory.asks.get_or_insert(now);
        }
        return Ok(left.with_y(0.0).normalize_or_zero() * speed);
    }
    if !leaps {
        return Ok(left.with_y(0.0).normalize_or_zero() * speed);
    }
    job.steer = match ticks {
        // One tick to get the speed, which `carry_out` works out, and in the next it leaps.
        0..=1 => Order::Push,
        2 => Order::Leap,
        _ => Order::Go,
    };
    Ok(left.with_y(0.0))
}

/// Sets the Steer, and what others may read.
fn carry_out(
    world: &mut World,
    space: &mut SystemState<SpatialQuery>,
    body: &Body,
    mut job: Job,
    now: u64,
) {
    let link = job.memory.as_ref().and_then(|memory| memory.link);
    let link = link.map(|link| OnLink {
        from: link.from + job.offset,
        to: link.to + job.offset,
        ..link
    });
    job.route.link = link.map(|link| link.id.0);
    if let (RouteState::AtDoor, Some(link)) = (job.route.state, link) {
        if link.since == now {
            let _ = signal::emit(world, link.id, "knocked", |_| json!(body.id));
        }
        if is_free(world, space, body, link) {
            job.on(Step::Free);
        }
    }
    let gravity = -world.resource::<Gravity>().0.y;
    let Some(character) = world.get::<Character>(body.entity) else {
        return;
    };
    let (jump, air_speed) = (character.jump_height, character.air_speed);
    let leaps = link.is_some_and(|link| link.by == Crossing::Jump);
    let velocity = match leaps && job.route.state == RouteState::Crossing {
        true => leap(
            body,
            job.velocity,
            link.map_or(0.0, |link| link.to.y),
            jump,
            gravity,
        ),
        false => job.velocity,
    };
    let full = match body.stands {
        true => body.speed,
        false => air_speed,
    };
    if let Some(mut steer) = world.get_mut::<Steer>(body.entity)
        && job.steer != Order::Free
    {
        steer.heading = 0.0;
        steer.go = (vec2(velocity.x, -velocity.z) / full.max(0.01)).clamp_length_max(1.0);
        steer.jump |= job.steer == Order::Leap;
        if job.steer == Order::Push {
            steer.drive = Some(Drive {
                velocity,
                turn: 0.0,
            });
        }
    }
    if let Some(mut route) = world.get_mut::<Route>(body.entity) {
        route.set_if_neq(job.route);
    }
    if let Some(mut track) = world.get_mut::<Track>(body.entity) {
        track.memory = job.memory;
    }
    for signal in job.tells {
        let _ = signal::emit(world, body.id, signal, |_| Value::Null);
    }
}

/// The level velocity with which a jump comes down at the other end, `left` away.
fn leap(body: &Body, left: Vec3, height: f32, jump: f32, gravity: f32) -> Vec3 {
    if !body.stands {
        return left;
    }
    let up = (2.0 * gravity.max(0.01) * jump).sqrt();
    let rest = up * up - 2.0 * gravity * (height - body.feet.y);
    // Without the height for it, as far as it can.
    let seconds = (up + rest.max(0.0).sqrt()) / gravity.max(0.01);
    left / seconds
}

/// Whether nothing but walkers is between the ends of a link.
fn is_free(
    world: &World,
    space: &mut SystemState<SpatialQuery>,
    body: &Body,
    link: OnLink,
) -> bool {
    /// Above kerbs and thresholds.
    const KNEE: f32 = 0.4;
    let (Ok(space), Ok(way)) = (space.get(world), Dir3::new(link.to - link.from)) else {
        return false;
    };
    let height = (body.height - KNEE).max(0.1);
    let form = Collider::cuboid(body.radius, height, body.radius);
    let from = link.from + Vec3::Y * (KNEE + height / 2.0);
    let far = link.from.distance(link.to);
    let config = avian3d::prelude::ShapeCastConfig::from_max_distance(far);
    let solid = |collider: Entity| {
        let of = world
            .get::<ColliderOf>(collider)
            .map_or(collider, |of| of.body);
        world.get::<Character>(of).is_none()
    };
    let hit = space.cast_shape_predicate(
        &form,
        from,
        Quat::IDENTITY,
        way,
        &config,
        &default(),
        &solid,
    );
    hit.is_none()
}

#[cfg(test)]
mod tests {
    use super::{RouteState::*, Step::*, *};

    #[test]
    fn every_state_and_event() {
        let states = [Idle, Seeking, Walking, AtDoor, Crossing, Arrived, Lost];
        let rows = [
            (NoGoal, [Idle; 7]),
            (NewGoal, [Seeking; 7]),
            (
                Way,
                [Idle, Walking, Walking, AtDoor, Crossing, Arrived, Walking],
            ),
            (NoWay, [Idle, Lost, Lost, AtDoor, Crossing, Arrived, Lost]),
            (
                End,
                [Idle, Seeking, Arrived, AtDoor, Crossing, Arrived, Lost],
            ),
            (
                DeadEnd,
                [Idle, Seeking, Lost, AtDoor, Crossing, Arrived, Lost],
            ),
            (
                Link,
                [Idle, Seeking, Crossing, AtDoor, Crossing, Arrived, Lost],
            ),
            (
                Door,
                [Idle, Seeking, AtDoor, AtDoor, Crossing, Arrived, Lost],
            ),
            (
                Free,
                [Idle, Seeking, Walking, Crossing, Crossing, Arrived, Lost],
            ),
            (
                Over,
                [Idle, Seeking, Walking, Walking, Walking, Arrived, Lost],
            ),
        ];
        for (event, expected) in rows {
            for (state, expected) in states.into_iter().zip(expected) {
                assert_eq!(next(state, event), expected, "{state:?} on {event:?}");
            }
        }
    }
}
