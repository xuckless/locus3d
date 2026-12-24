//! Placing cameras and cutting between them: looking through one in the editor's view, putting one where it has somebody in
//! its picture, and a list of shots that a game shows one after the other, by cuts and glides.

use bevy::prelude::*;
use bevy_transform_interpolation::prelude::{RotationInterpolation, TranslationInterpolation};
use locus_protocol::{CommandError, Framed, Id, Mode, Shot, Through};
use serde_json::json;

use crate::bones::Found;
use crate::cameras::{self, Eye, HELP, place};
use crate::edit::{self, Gesture};
use crate::ids::{Ids, SceneId};
use crate::look;
use crate::mode::Game;
use crate::origin::Origin;
use crate::shape::Lens;
use crate::{Screen, TICK_HZ, follow, signal, timeline};

/// Shows the game through one camera after the other, each for a time, as a film is cut, or gliding from one to the next. It emits "cut" with the number of
/// the shot that begins, from 0, and "ended" after the last one, unless it is looped. Then the game is seen as without it.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Shots {
    /// A script turns it on to begin. The engine turns it off at the end.
    pub playing: bool,
    pub looped: bool,
    pub list: Vec<ShotOf>,
}

#[derive(Reflect, Clone, Debug)]
#[reflect(Default)]
#[type_path = "locus"]
pub struct ShotOf {
    /// The id of an entity with a Camera3d.
    pub camera: u64,
    pub seconds: f32,
    /// For how many of them the view comes over from the camera before it. 0 cuts.
    pub glide: f32,
}

impl Default for ShotOf {
    fn default() -> Self {
        Self {
            camera: 0,
            seconds: 3.0,
            glide: 0.0,
        }
    }
}

/// Which of its `Shots` is seen. The engine puts it beside them while they play.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Showing {
    pub shot: u32,
    /// Since it began.
    pub ticks: u32,
    /// The camera before it, 0 if there was none.
    pub from: u64,
}

pub fn check_shots(shots: &mut Shots) -> Result<(), String> {
    for ShotOf { seconds, glide, .. } in &shots.list {
        if !(seconds.is_finite() && *seconds > 0.0) {
            return Err("a shot lasts longer than 0 seconds".into());
        }
        if !(0.0..=*seconds).contains(glide) {
            return Err("the `glide` of a shot is from 0 to its `seconds`".into());
        }
    }
    Ok(())
}

/// What the game is seen through while it glides from one of the scene's cameras to another. Between those it rests.
#[derive(Component)]
struct Glider;

/// The view that goes with a camera of the scene.
#[derive(Resource, Default)]
pub struct Looking(Option<Seat>);

struct Seat {
    of: Through,
    /// Where the Eye was before, and will be again.
    before: Transform,
    /// The Eye and the camera when they last were in one place, and the engine's zero then.
    eye: Transform,
    camera: Transform,
    origin: Vec3,
    /// Grows with every new drag.
    drags: u64,
    moving: bool,
}

/// Of the gestures of the view. The brush and the joints have the numbers after it.
const CLIENT: u64 = u64::MAX - 2;

#[derive(Default, Reflect, GizmoConfigGroup)]
struct Cones;

pub fn plugin(app: &mut App) {
    app.init_resource::<Looking>()
        .insert_gizmo_config(
            Cones,
            GizmoConfig {
                render_layers: HELP,
                ..default()
            },
        )
        .add_systems(Update, cones.pipe(draw))
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn((Glider, Camera3d::default(), Transform::default()));
        })
        .add_systems(FixedPreUpdate, play)
        // When all that moves cameras has done so.
        .add_systems(FixedPostUpdate, glide.after(follow::follow));
}

pub fn through(world: &World) -> Option<Through> {
    Some(world.resource::<Looking>().0.as_ref()?.of)
}

fn eye(world: &mut World) -> Option<Entity> {
    let mut eyes = world.query_filtered::<Entity, With<Eye>>();
    eyes.single(world).ok()
}

/// Sits down at a camera, or leaves it.
pub fn sit(world: &mut World, id: Option<Id>, ratio: Option<f32>) -> Result<(), CommandError> {
    if ratio.is_some_and(|ratio| !(0.1..=10.0).contains(&ratio)) {
        return Err(CommandError::BadValue(
            "`ratio` is the picture's width by its height, from 0.1 to 10, such as 1.78".into(),
        ));
    }
    let camera = id.map(|id| cameras::of(world, id)).transpose()?;
    if id.is_none() && through(world).is_none() {
        return Ok(());
    }
    if matches!(world.resource::<Screen>(), Screen::Headless | Screen::NoGpu) {
        return Err(CommandError::NoView(
            "without an editor or a window there is no view; `frame` places a camera, and screenshot and look take the camera to look through"
                .into(),
        ));
    }
    let Some(eye) = eye(world) else {
        return Ok(());
    };
    let old = world.resource_mut::<Looking>().0.take();
    let now = *world.get::<Transform>(eye).expect("a camera has a place");
    let origin = world.resource::<Origin>().0;
    let before = old.map_or(now, |seat| moved(seat.before, seat.origin - origin));
    let Some((id, camera)) = id.zip(camera) else {
        world
            .entity_mut(eye)
            .insert((before, Projection::from(&Lens::default())));
        return Ok(());
    };
    let camera = seat_of(world, camera);
    world.entity_mut(eye).insert(camera);
    world.resource_mut::<Looking>().0 = Some(Seat {
        of: Through { id, ratio },
        before,
        eye: camera,
        camera,
        origin,
        drags: 0,
        moving: false,
    });
    Ok(())
}

/// For a scene just opened: whoever looked through a camera of the last one looks at nothing there.
pub fn forget(world: &mut World) {
    if world.resource_mut::<Looking>().0.take().is_some()
        && let Some(eye) = eye(world)
    {
        world
            .entity_mut(eye)
            .insert(Projection::from(&Lens::default()));
    }
}

fn moved(place: Transform, by: Vec3) -> Transform {
    place.with_translation(place.translation + by)
}

/// Where a camera is, without its scale, which makes no difference to what it sees.
fn seat_of(world: &World, camera: Entity) -> Transform {
    place(world, camera)
        .compute_transform()
        .with_scale(Vec3::ONE)
}

/// Whether nobody moved the one from the other: they may differ by what is lost on the way through a parent.
fn is_same(one: Transform, other: Transform) -> bool {
    let scale = one.translation.abs().max_element().max(1.0);
    one.translation.distance(other.translation) <= 1e-5 * scale
        && one.rotation.dot(other.rotation).abs() >= 1.0 - 1e-6
}

/// Whoever of the two was moved, the view or the camera, takes the other along.
pub fn go_along(world: &mut World) {
    let Some(mut seat) = world.resource_mut::<Looking>().0.take() else {
        return;
    };
    let camera = cameras::of(world, seat.of.id).ok();
    let (Some(eye), Some(camera)) = (eye(world), camera) else {
        // It is gone. Undo may bring it back, but the view is free by then.
        world.resource_mut::<Looking>().0 = Some(seat);
        let _ = sit(world, None, None);
        return;
    };
    let origin = world.resource::<Origin>().0;
    let by = seat.origin - origin;
    seat.origin = origin;
    for place in [&mut seat.before, &mut seat.eye, &mut seat.camera] {
        *place = moved(*place, by);
    }
    let view = *world.get::<Transform>(eye).expect("a camera has a place");
    // Where a moment of a timeline that is shown has it.
    let covered = timeline::place(world, camera);
    let there = covered.map_or_else(
        || seat_of(world, camera),
        |(_, local)| {
            let parent = world.get::<ChildOf>(camera).map(ChildOf::parent);
            let parent = parent.map_or(GlobalTransform::IDENTITY, |parent| place(world, parent));
            let there = parent.mul_transform(local).compute_transform();
            there.with_scale(Vec3::ONE)
        },
    );
    let is_edited = world.resource::<Game>().mode() == Mode::Edit;
    let is_moved = !is_same(view, seat.eye) && is_edited;
    if is_moved {
        if !seat.moving {
            seat.drags += 1;
        }
        let gesture = Gesture {
            client: CLIENT,
            number: seat.drags,
        };
        match covered {
            Some((timeline, _)) => edit::by_hand(world, &[timeline], Some(gesture), |world| {
                let to = cameras::local(world, camera, view);
                timeline::take(world, camera, to);
            }),
            None => edit::by_hand(world, &[seat.of.id], Some(gesture), |world| {
                cameras::put(world, camera, view);
            }),
        }
        seat.eye = view;
        seat.camera = view;
    } else if !is_same(there, seat.camera) {
        world.entity_mut(eye).insert(there);
        seat.eye = there;
        seat.camera = there;
    }
    let buttons = world.resource::<ButtonInput<MouseButton>>();
    seat.moving = is_moved || seat.moving && buttons.get_pressed().next().is_some();
    let lens = world.get::<Lens>(camera).cloned().unwrap_or_default();
    let size = cameras::view_size(world);
    let lens = Lens {
        fov: whole_fov(lens.fov, seat.of.ratio, size.x / size.y),
        ..lens
    };
    world.entity_mut(eye).insert(Projection::from(&lens));
    world.resource_mut::<Looking>().0 = Some(seat);
}

/// The angle at which a view shows all of a picture that is wider than itself.
fn whole_fov(fov: f32, ratio: Option<f32>, view: f32) -> f32 {
    let wider = (ratio.unwrap_or(view) / view).max(1.0);
    (((fov.to_radians() / 2.0).tan() * wider).atan() * 2.0).to_degrees()
}

/// What part of a box a kind of shot shows, from the top, and how much more than that.
fn part(shot: Shot) -> (f32, f32) {
    match shot {
        Shot::Wide => (1.0, 2.5),
        Shot::Full => (1.0, 1.15),
        Shot::Medium => (0.5, 1.15),
        Shot::CloseUp => (0.2, 1.3),
    }
}

pub struct Framing<'a> {
    pub on: &'a [Id],
    pub shot: Shot,
    pub around: f32,
    pub above: f32,
    pub over: Option<Id>,
}

/// Asked once all is where it is seen.
pub fn frame(world: &mut World, id: Id, framing: Framing) -> Result<Framed, CommandError> {
    let camera = cameras::of(world, id)?;
    let Framing {
        on,
        shot,
        around,
        above,
        over,
    } = framing;
    if !(around.is_finite() && (-89.0..=89.0).contains(&above)) {
        return Err(CommandError::BadValue(
            "`above` is from -89 to 89 degrees".into(),
        ));
    }
    let (min, max) = look::bounds(world, on)?;
    let known = world.resource::<Ids>();
    let seen: Vec<Found> = on.iter().filter_map(|id| known.get(*id)).collect();
    let front = place(world, seen[0]).rotation() * Vec3::NEG_Z;
    // One that lies has its front above or below.
    let front = front.with_y(0.0).try_normalize().unwrap_or(Vec3::NEG_Z);
    let size = max - min;
    let (eye, at) = match over {
        Some(over) => {
            let (low, high) = look::bounds(world, &[over])?;
            let tall = high.y - low.y;
            let at = min.midpoint(max).with_y(max.y - size.y * 0.15);
            let from = low.midpoint(high).with_y(high.y - tall * 0.08);
            let away = (from - at).with_y(0.0).try_normalize();
            let away = away.ok_or_else(|| {
                CommandError::BadValue("`over` stands where the others are".into())
            })?;
            // Over the right shoulder, as they look at each other.
            let side = away.cross(Vec3::NEG_Y);
            (from + away * tall * 0.45 + side * tall * 0.22, at)
        }
        None => {
            let (much, room) = part(shot);
            let tall = size.y * much;
            let at = min.midpoint(max).with_y(max.y - tall / 2.0);
            let wide = size.xz().length();
            // Of one alone what is beside a face may be cut, of several nobody.
            let wide = if on.len() > 1 {
                wide
            } else {
                wide.min(tall * 1.2)
            };
            let view = cameras::view_size(world);
            let ratio = through(world).filter(|through| through.id == id);
            let ratio = ratio.and_then(|through| through.ratio);
            let ratio = ratio.unwrap_or(view.x / view.y);
            let lens = world.get::<Lens>(camera).cloned().unwrap_or_default();
            let half = (lens.fov.to_radians() / 2.0).tan();
            let distance = (tall / 2.0 / half).max(wide / 2.0 / (half * ratio)) * room;
            // From the near side of it.
            let distance = (distance + size.xz().min_element() / 2.0).max(lens.near * 2.0);
            // The right side of one that looks at the camera is on its left.
            let turn = Quat::from_axis_angle(Vec3::Y, -around.to_radians());
            let away = turn * front;
            let tilt = Quat::from_axis_angle(away.cross(Vec3::Y), above.to_radians());
            (at + tilt * away * distance, at)
        }
    };
    let to = Transform::from_translation(eye).looking_at(at, Vec3::Y);
    edit::by_hand(world, &[id], None, |world| cameras::put(world, camera, to));
    let line = Ray3d::new(eye, Dir3::new(at - eye).unwrap_or(Dir3::NEG_Z));
    let beside: Vec<Entity> = (seen.into_iter().map(Found::stands_for))
        .chain([camera])
        .collect();
    let hit = look::first_hit_beside(world, line, &beside);
    let distance = eye.distance(at);
    Ok(Framed {
        distance,
        hidden_by: hit.filter(|hit| hit.distance < distance).map(|hit| hit.id),
    })
}

fn ticks(seconds: f32) -> u32 {
    (f64::from(seconds) * TICK_HZ).round() as u32
}

/// What the shots of the scene show: those of the lowest id, if there are several.
struct Seen {
    camera: Entity,
    /// While it comes over: from which camera, and how much of the way is over.
    from: Option<(Entity, f32)>,
}

fn seen(world: &mut World) -> Option<Seen> {
    let mut found = world.query::<(&SceneId, &Shots, &Showing)>();
    let (_, shots, showing) = found.iter(world).min_by_key(|(id, ..)| id.0)?;
    let shot = shots.list.get(showing.shot as usize)?;
    let (long, gone, from) = (ticks(shot.glide), showing.ticks, showing.from);
    let camera = cameras::of(world, Id(shot.camera)).ok()?;
    let from = cameras::of(world, Id(from)).ok();
    let from = from.filter(|_| gone < long);
    Some(Seen {
        camera,
        from: from.map(|from| (from, gone as f32 / long as f32)),
    })
}

/// The camera that the shots of the scene show now.
pub fn shown(world: &mut World) -> Option<Entity> {
    let Seen { camera, from } = seen(world)?;
    match from {
        Some(_) => glider(world),
        None => Some(camera),
    }
}

fn glider(world: &mut World) -> Option<Entity> {
    let mut gliders = world.query_filtered::<Entity, With<Glider>>();
    gliders.single(world).ok()
}

/// Puts the glider between the two cameras, wherever those have got to.
fn glide(world: &mut World) {
    let (Some(glider), Some(Seen { camera, from })) = (glider(world), seen(world)) else {
        return;
    };
    let Some((from, part)) = from else {
        return;
    };
    // Still at both ends.
    let part = part * part * (3.0 - 2.0 * part);
    let [a, b] = [from, camera].map(|camera| {
        let lens = world.get::<Lens>(camera).cloned().unwrap_or_default();
        (seat_of(world, camera), lens)
    });
    let place = Transform {
        translation: a.0.translation.lerp(b.0.translation, part),
        rotation: a.0.rotation.slerp(b.0.rotation, part),
        scale: Vec3::ONE,
    };
    let lens = Lens {
        fov: a.1.fov.lerp(b.1.fov, part),
        near: a.1.near.lerp(b.1.near, part),
        ..b.1
    };
    // At its first tick it is there at once, and is eased from there on.
    let is_new = part == 0.0;
    let mut glider = world.entity_mut(glider);
    glider.insert((place, GlobalTransform::from(place), lens));
    if is_new {
        glider.remove::<(TranslationInterpolation, RotationInterpolation)>();
    } else if !glider.contains::<TranslationInterpolation>() {
        glider.insert((TranslationInterpolation, RotationInterpolation));
    }
}

/// One tick of all shots.
fn play(world: &mut World) {
    let mut found = world.query::<(&SceneId, Entity, &Shots, Option<&Showing>)>();
    let mut found: Vec<(Id, Entity, Shots, Option<Showing>)> = (found.iter(world))
        .map(|(id, entity, shots, showing)| (id.0, entity, shots.clone(), showing.cloned()))
        .collect();
    found.sort_by_key(|(id, ..)| *id);
    for (id, entity, shots, showing) in found {
        let next = match (shots.playing, showing.clone()) {
            (false, None) => continue,
            (false, Some(_)) => {
                world.entity_mut(entity).remove::<Showing>();
                continue;
            }
            (true, None) => 0,
            (
                true,
                Some(Showing {
                    shot,
                    ticks: gone,
                    from,
                }),
            ) => match shots.list.get(shot as usize) {
                Some(this) if gone + 1 < ticks(this.seconds) => {
                    let ticks = gone + 1;
                    let showing = Showing { shot, ticks, from };
                    world.entity_mut(entity).insert(showing);
                    continue;
                }
                _ => shot + 1,
            },
        };
        let camera = showing.and_then(|showing| shots.list.get(showing.shot as usize));
        let from = match camera {
            Some(last) => last.camera,
            None => {
                let camera = cameras::scene_camera(world);
                let id = camera.and_then(|camera| world.get::<SceneId>(camera));
                id.map_or(0, |id| id.0.0)
            }
        };
        let next = match shots.looped && !shots.list.is_empty() {
            true => next % shots.list.len() as u32,
            false => next,
        };
        let is_over = next as usize >= shots.list.len();
        let mut entity = world.entity_mut(entity);
        let (name, data) = match is_over {
            true => {
                entity.remove::<Showing>();
                entity.insert(Shots {
                    playing: false,
                    ..shots
                });
                ("ended", json!(null))
            }
            false => {
                entity.insert(Showing {
                    shot: next,
                    ticks: 0,
                    from,
                });
                ("cut", json!(next))
            }
        };
        let _ = signal::emit(world, id, name, |_| data);
    }
}

/// The edges of what the scene's cameras see, a little way out: where they are and where they look.
fn cones(world: &mut World) -> Vec<(Transform, Vec2)> {
    if cameras::eye_in_use(world).is_none() {
        return Vec::new();
    }
    let size = cameras::view_size(world);
    let sat = through(world).map(|through| through.id);
    let mut found = world.query_filtered::<(Entity, &SceneId, Option<&Lens>), With<Camera3d>>();
    let found: Vec<(Entity, f32)> = (found.iter(world))
        .filter(|(_, id, _)| Some(id.0) != sat)
        .map(|(entity, _, lens)| (entity, lens.cloned().unwrap_or_default().fov))
        .collect();
    let cone = |(entity, fov): (Entity, f32)| {
        let half = (fov.min(170.0).to_radians() / 2.0).tan();
        (seat_of(world, entity), vec2(half * size.x / size.y, half))
    };
    found.into_iter().map(cone).collect()
}

fn draw(In(cones): In<Vec<(Transform, Vec2)>>, mut gizmos: Gizmos<Cones>) {
    /// How far out, in metres.
    const FAR: f32 = 0.6;
    let color = Color::srgb(0.55, 0.65, 0.95);
    for (at, half) in cones {
        let half = half * FAR;
        let turned = |x: f32, y: f32| at.transform_point(vec3(x, y, -FAR));
        let corners = [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
        let corners = corners.map(|(x, y)| turned(x * half.x, y * half.y));
        for (index, corner) in corners.iter().enumerate() {
            gizmos.line(at.translation, *corner, color);
            gizmos.line(*corner, corners[(index + 1) % 4], color);
        }
        // Which side is up.
        let top = turned(0.0, half.y * 1.3);
        gizmos.line(corners[0].lerp(corners[1], 0.35), top, color);
        gizmos.line(corners[0].lerp(corners[1], 0.65), top, color);
    }
}
