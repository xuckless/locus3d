//! The `film` command: how one figure moves, in pictures of it alone and in the places of its bones, for whoever can't watch
//! a video.
//!
//! The game runs once, and nobody knows the way before. So a named view is drawn without perspective, each time around the
//! figure and finer than asked for; at the end all are brought into the one frame that holds them.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use bevy::camera::visibility::{RenderLayers, VisibilitySystems};
use bevy::camera::{RenderTarget, ScalingMode};
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use image::{Rgba, RgbaImage};
use locus_protocol::{Amount, Command, CommandError, Id, Reply, Side, Span, View};
use rayon::prelude::*;
use serde::Serialize;

use crate::bones::Bones;
use crate::cameras::{ALONE, Alone, Shutter, place};
use crate::execute::{self, Answer, Inbox, Ran};
use crate::ids::Ids;
use crate::look::{self, Sight};
use crate::mode::Game;
use crate::origin::Origin;
use crate::picture::{LEAST, Picture, ShadersMissing, canvas};
use crate::{TICK_HZ, levels};

pub struct Order {
    pub id: Id,
    pub path: PathBuf,
    pub ticks: u32,
    pub every: u32,
    pub views: Vec<View>,
    pub size: UVec2,
    pub with: Vec<Span>,
}

/// A picture is drawn so many times as fine as it is written, both ways.
const FINER: u32 = 2;

pub struct Film {
    id: Id,
    path: PathBuf,
    ticks: u32,
    every: u32,
    size: UVec2,
    /// What is held from which tick on.
    held: BTreeMap<u32, BTreeMap<String, Amount>>,
    top: Entity,
    /// The figures below it, each with the place of a bone in it.
    bones: Vec<(Entity, usize)>,
    named: Vec<Bone>,
    /// Of every tick so far.
    frames: Vec<Frame>,
    views: Vec<Eye>,
    camera: Option<Entity>,
    step: Step,
}

enum Step {
    /// The camera draws, and nothing is kept.
    Warming {
        frames: u32,
    },
    Running,
    /// A frame has gone by since the last tick, so all is known of it. This view is next.
    Shooting {
        view: usize,
    },
    /// Waits for the last pictures to come from the GPU.
    Developing,
    /// The scene without the figure, from this view.
    Scene {
        view: usize,
        picture: Picture,
    },
}

/// The files, for `crates/motion` and for agents.
#[derive(Serialize)]
struct Written<'a> {
    version: u32,
    hz: f64,
    size: [u32; 2],
    views: Vec<Seen<'a>>,
    bones: &'a [Bone],
    frames: Vec<&'a Frame>,
}

#[derive(Serialize)]
struct Seen<'a> {
    name: &'a str,
    /// Column by column.
    clip_from_world: [f32; 16],
    eye: [f32; 3],
}

#[derive(Serialize)]
struct Bone {
    name: String,
    parent: Option<usize>,
}

/// Where all is at the end of a tick: places in the world, and rotations.
#[derive(Serialize)]
struct Frame {
    tick: u64,
    root: [f32; 7],
    bones: Vec<[f32; 7]>,
}

struct Eye {
    name: String,
    /// In the world, whatever the engine's zero is.
    pose: Transform,
    lens: Lens,
    /// The one frame of all its pictures.
    frame: Rect,
    /// How far the nearest thing of the figure ever was, along the line of sight.
    near: f32,
}

/// Where a point is in the picture, right and down: in metres from the eye without perspective, else as a share of it.
enum Lens {
    Flat,
    /// The optics of the scene's camera, and the whole picture.
    Deep(Projection),
}

/// One picture as the GPU gave it, cut to what is on it.
struct Shot {
    view: usize,
    index: usize,
    /// What the whole of it shows.
    window: Rect,
    cut: URect,
    /// Red, green, blue and alpha of the pixels in `cut`. Colours are multiplied with alpha.
    pixels: Vec<[u8; 4]>,
}

/// Those that came back, on the camera.
#[derive(Component, Default)]
struct Reel(Vec<Shot>);

/// Has the camera of a film see one figure, by the layers that things are on. Those are set for each frame and taken back
/// after it: cloth and levels of detail use them too.
#[derive(Resource)]
struct Set {
    top: Entity,
    stage: Stage,
    before: Vec<(Entity, Option<RenderLayers>)>,
}

#[derive(Clone, Copy)]
enum Stage {
    /// The film's camera sees only the figure. It has the lights and shadows of the scene.
    Figure,
    /// Others do not see it, nor its shadow.
    Scene,
}

pub fn plugin(app: &mut App) {
    app.add_systems(First, strike.run_if(resource_exists::<Set>))
        .add_systems(
            PostUpdate,
            set.run_if(resource_exists::<Set>)
                .after(levels::choose)
                .before(VisibilitySystems::CheckVisibility),
        );
}

fn set(world: &mut World) {
    let all = RenderLayers::default();
    let &Set { top, stage, .. } = world.resource();
    let (figure, light) = match stage {
        Stage::Figure => (all.clone().union(&ALONE), Some(all.union(&ALONE))),
        Stage::Scene => (ALONE, None),
    };
    let mut wanted = Vec::new();
    if let Some(light) = light {
        type Lights = Or<(With<DirectionalLight>, With<PointLight>, With<SpotLight>)>;
        let mut lights = world.query_filtered::<Entity, Lights>();
        wanted.extend(lights.iter(world).map(|entity| (entity, light.clone())));
    }
    let mut left = vec![top];
    while let Some(entity) = left.pop() {
        left.extend(world.get::<Children>(entity).into_iter().flatten());
        let is_seen = world.get::<RenderLayers>(entity) != Some(&RenderLayers::none());
        if is_seen && world.get::<Mesh3d>(entity).is_some() {
            wanted.push((entity, figure.clone()));
        }
    }
    let mut before = Vec::new();
    for (entity, layers) in wanted {
        // One may be below another entity that is gone.
        if let Ok(mut entity) = world.get_entity_mut(entity) {
            before.push((entity.id(), entity.take::<RenderLayers>()));
            entity.insert(layers);
        }
    }
    world.resource_mut::<Set>().before = before;
}

fn strike(world: &mut World) {
    for (entity, layers) in std::mem::take(&mut world.resource_mut::<Set>().before) {
        if let Ok(mut entity) = world.get_entity_mut(entity) {
            match layers {
                Some(layers) => entity.insert(layers),
                None => entity.remove::<RenderLayers>(),
            };
        }
    }
}

/// From where a side of a figure is seen that looks along -Z, and what is up in the picture.
fn from_side(side: Side) -> (Vec3, Vec3) {
    match side {
        Side::Side => (Vec3::X, Vec3::Y),
        Side::Front => (Vec3::NEG_Z, Vec3::Y),
        Side::Back => (Vec3::Z, Vec3::Y),
        Side::Top => (Vec3::Y, Vec3::NEG_Z),
        Side::ThreeQuarter => (vec3(1.0, 0.5, -1.0), Vec3::Y),
    }
}

fn numbers(place: GlobalTransform, origin: Vec3) -> [f32; 7] {
    let (_, turn, at) = place.to_scale_rotation_translation();
    let [x, y, z] = (at + origin).to_array();
    let [i, j, k, w] = turn.to_array();
    [x, y, z, i, j, k, w]
}

fn bad(text: &str) -> CommandError {
    CommandError::BadValue(text.into())
}

impl Film {
    pub fn start(world: &mut World, order: Order) -> Result<Self, CommandError> {
        /// Of all pictures, which are kept until the end.
        const BYTES: u64 = 2 << 30;
        const TICKS: u32 = 300 * TICK_HZ as u32;
        let Order {
            id,
            path,
            ticks,
            every,
            views,
            size,
            with,
        } = order;
        let found = world.resource::<Ids>().get(id);
        let top = found.ok_or(CommandError::NoEntity(id))?;
        let top = top.whole().ok_or_else(|| {
            bad("this is a bone; film the entity with its Model, which has them all")
        })?;
        if !(1..=TICKS).contains(&ticks) {
            return Err(CommandError::BadValue(format!(
                "a film is of 1 to {TICKS} ticks"
            )));
        }
        if every == 0 || (every > ticks && !views.is_empty()) {
            return Err(bad("`every` is from 1 to `ticks`"));
        }
        if size.min_element() < 16 || size.max_element() > 2048 {
            return Err(bad("`size` is from 16 to 2048 pixels each way"));
        }
        let most = BYTES / (u64::from(FINER * FINER) * 4 * u64::from(size.element_product()));
        if u64::from(ticks / every) * views.len() as u64 > most {
            return Err(CommandError::BadValue(format!(
                "at most {most} pictures of this size in one film: raise `every`, or take fewer ticks, fewer views or a smaller `size`"
            )));
        }
        let mut held = BTreeMap::new();
        let mut from: u32 = 0;
        for span in with {
            crate::action::held(world, &span.actions)?;
            held.insert(from, span.actions);
            from = from.saturating_add(span.ticks);
        }
        if from > ticks {
            return Err(CommandError::BadValue(format!(
                "`with` is of {from} ticks, and the film only of {ticks}"
            )));
        }
        if !held.is_empty() {
            held.insert(from, default());
        }

        let (mut bones, mut named) = (Vec::new(), Vec::new());
        let mut left = vec![top];
        while let Some(figure) = left.pop() {
            left.extend(world.get::<Children>(figure).into_iter().flatten().rev());
            let Some(own) = world.get::<Bones>(figure) else {
                continue;
            };
            let first = bones.len();
            for (at, above) in own.skeleton.above.iter().enumerate() {
                bones.push((figure, at));
                let name = own.found(figure, at).and_then(|bone| bone.name(world));
                named.push(Bone {
                    name: name.unwrap_or_default(),
                    parent: above.map(|above| first + above),
                });
            }
        }
        let mut film = Self {
            id,
            path,
            ticks,
            every,
            size,
            held,
            top,
            bones,
            named,
            frames: Vec::new(),
            views: Vec::new(),
            camera: None,
            step: Step::Running,
        };
        if !views.is_empty() {
            film.set_up(world, views)?;
        }
        for view in &film.views {
            let directory = film.path.join(&view.name);
            clear(&directory).map_err(|error| failed(&directory, error))?;
        }
        fs::create_dir_all(&film.path).map_err(|error| failed(&film.path, error))?;
        if !film.views.is_empty() {
            film.roll(world);
        }
        Ok(film)
    }

    fn set_up(&mut self, world: &mut World, views: Vec<View>) -> Result<(), CommandError> {
        ShadersMissing::of(world)?;
        let origin = world.resource::<Origin>().0;
        let (min, max) = look::bounds(world, &[self.id])?;
        let middle = min.midpoint(max) + origin;
        let ahead = place(world, self.top).rotation() * Vec3::NEG_Z;
        let ahead = ahead.with_y(0.0).normalize_or(Vec3::NEG_Z);
        let turn = Quat::from_rotation_y((-ahead.x).atan2(-ahead.z));
        for (index, view) in views.into_iter().enumerate() {
            let (name, pose, lens) = match view {
                View::Named(side) => {
                    let (from, up) = from_side(side);
                    let name = serde_json::to_value(side).expect("a word");
                    let pose =
                        Transform::from_translation(middle).looking_to(turn * -from, turn * up);
                    (name.as_str().expect("a word").to_owned(), pose, Lens::Flat)
                }
                View::From(viewpoint) => {
                    let sight = Sight::new(world, Some(viewpoint), None)?;
                    let sight = Sight::of(sight.pose, sight.projection, self.size.as_vec2());
                    let mut pose = sight.pose;
                    pose.translation += origin;
                    (format!("view_{index}"), pose, Lens::Deep(sight.projection))
                }
            };
            if self.views.iter().any(|other| other.name == name) {
                return Err(CommandError::BadValue(format!(
                    "`views` has {name:?} twice"
                )));
            }
            self.views.push(Eye {
                name,
                pose,
                lens,
                frame: Rect::from_corners(Vec2::ZERO, Vec2::ONE),
                near: f32::INFINITY,
            });
        }
        Ok(())
    }

    /// Puts the camera there and has it begin.
    fn roll(&mut self, world: &mut World) {
        let image = canvas(self.size * FINER);
        let image = world.resource_mut::<Assets<Image>>().add(image);
        let camera = world.spawn((
            (Shutter, Alone, ALONE),
            Camera3d::default(),
            Camera {
                clear_color: ClearColorConfig::Custom(Color::NONE),
                ..default()
            },
            RenderTarget::Image(image.into()),
            Reel::default(),
        ));
        self.camera = Some(camera.id());
        self.step = Step::Warming { frames: 0 };
        world.insert_resource(Set {
            top: self.top,
            stage: Stage::Figure,
            before: Vec::new(),
        });
    }

    fn pack_up(&mut self, world: &mut World) {
        if let Some(camera) = self.camera.take() {
            world.despawn(camera);
        }
        world.remove_resource::<Set>();
    }

    /// Called once a frame, until it gives the answer.
    pub fn go_on(mut self: Box<Self>, world: &mut World) -> Result<Answer, Box<Self>> {
        world.resource::<Inbox>().hurry();
        match self.advance(world) {
            Ok(false) => Err(self),
            Ok(true) => {
                self.pack_up(world);
                Ok(Ok(Reply::Done))
            }
            Err(error) => {
                self.pack_up(world);
                Ok(Err(error))
            }
        }
    }

    /// As far as this frame goes. Whether all is done.
    fn advance(&mut self, world: &mut World) -> Result<bool, CommandError> {
        loop {
            match &mut self.step {
                Step::Warming { frames } => {
                    if ShadersMissing::of(world)?.waits(*frames, LEAST) {
                        *frames += 1;
                        for view in 0..self.views.len() {
                            self.aim(world, view)?;
                        }
                        return Ok(false);
                    }
                    self.step = Step::Running;
                }
                Step::Running => {
                    let done = self.frames.len() as u32;
                    if let Some(actions) = self.held.remove(&done) {
                        execute::repeat(
                            world,
                            Command::Hold {
                                keys: Vec::new(),
                                buttons: Vec::new(),
                                pointer: [0.0; 2],
                                actions,
                            },
                        );
                    }
                    if done == self.ticks {
                        if self.views.is_empty() {
                            self.write()?;
                            return Ok(true);
                        }
                        self.step = Step::Developing;
                        continue;
                    }
                    let held = self.held.keys().next().copied().unwrap_or(self.ticks);
                    let picture = (done / self.every + 1) * self.every;
                    let until = held.min(picture).min(self.ticks);
                    if let Ran::Some(_) | Ran::Unscripted(_) =
                        execute::run(world, until - done, |world| self.note(world))
                    {
                        return Ok(false);
                    }
                    if until == picture && !self.views.is_empty() {
                        self.step = Step::Shooting { view: 0 };
                        return Ok(false);
                    }
                }
                Step::Shooting { view } => {
                    let view = *view;
                    self.shoot(world, view)?;
                    self.step = match view + 1 == self.views.len() {
                        true => Step::Running,
                        false => Step::Shooting { view: view + 1 },
                    };
                    return Ok(false);
                }
                Step::Developing => {
                    let camera = self.camera.expect("there are views");
                    let mut reel = world.get_mut::<Reel>(camera).expect("made with one");
                    if reel.0.len() < self.filmed().count() * self.views.len() {
                        return Ok(false);
                    }
                    let shots = std::mem::take(&mut reel.0);
                    world.despawn(camera);
                    self.camera = None;
                    self.develop(shots)?;
                    self.write()?;
                    world.resource_mut::<Set>().stage = Stage::Scene;
                    self.step = self.scene(world, 0)?;
                }
                Step::Scene { .. } => {
                    let step = std::mem::replace(&mut self.step, Step::Running);
                    let Step::Scene { view, picture } = step else {
                        unreachable!("just matched");
                    };
                    match picture.go_on(world) {
                        Err(picture) => {
                            self.step = Step::Scene { view, picture };
                            return Ok(false);
                        }
                        Ok(answer) => drop(answer?),
                    }
                    if view + 1 == self.views.len() {
                        return Ok(true);
                    }
                    self.step = self.scene(world, view + 1)?;
                }
            }
        }
    }

    /// Writes down where all is at the end of a tick.
    fn note(&mut self, world: &World) {
        let origin = world.resource::<Origin>().0;
        let last = self.frames.last();
        let bone = |(index, (figure, at)): (usize, &(Entity, usize))| {
            let found = (world.get::<Bones>(*figure)).and_then(|bones| bones.found(*figure, *at));
            match (found, last) {
                (Some(bone), _) => numbers(place(world, bone), origin),
                // One that the game took away stays where it was.
                (None, Some(last)) => last.bones[index],
                (None, None) => numbers(GlobalTransform::IDENTITY, Vec3::ZERO),
            }
        };
        self.frames.push(Frame {
            tick: world.resource::<Game>().tick(),
            root: numbers(place(world, self.top), origin),
            bones: self.bones.iter().enumerate().map(bone).collect(),
        });
    }

    /// The ticks that there are pictures of.
    fn filmed(&self) -> impl Iterator<Item = &Frame> {
        let every = self.every as usize;
        self.frames.iter().skip(every - 1).step_by(every)
    }

    /// Turns the camera to where the figure is now, and says what it has in its picture.
    fn aim(&mut self, world: &mut World, view: usize) -> Result<Rect, CommandError> {
        /// Around the figure, in metres.
        const ROOM: f32 = 0.05;
        let origin = world.resource::<Origin>().0;
        let (min, max) = look::bounds(world, &[self.id])?;
        let view = &mut self.views[view];
        let [right, up, back] = [view.pose.right(), view.pose.up(), view.pose.back()];
        let eye = view.pose.translation - origin;
        let corners = [min, max];
        let corners = (0..8).map(|at| {
            let corner = vec3(
                corners[at & 1].x,
                corners[at >> 1 & 1].y,
                corners[at >> 2].z,
            );
            let from_eye = corner - eye;
            vec3(
                from_eye.dot(*right),
                -from_eye.dot(*up),
                -from_eye.dot(*back),
            )
        });
        let (min, max) = look::span(&corners.collect::<Vec<_>>());
        view.near = view.near.min(min.z);
        let (pose, projection, window) = match &view.lens {
            Lens::Flat => {
                let around = Rect {
                    min: min.xy() - ROOM,
                    max: max.xy() + ROOM,
                };
                let window = widened(around, self.size);
                let at = window.center();
                let mut pose = view.pose;
                pose.translation = eye + right * at.x - up * at.y - *back * (min.z - ROOM);
                (pose, flat(window, max.z - min.z + 2.0 * ROOM), window)
            }
            Lens::Deep(projection) => {
                let pose = view.pose.with_translation(eye);
                (pose, projection.clone(), view.frame)
            }
        };
        let camera = self.camera.expect("there are views");
        world.entity_mut(camera).insert((pose, projection));
        Ok(window)
    }

    fn shoot(&mut self, world: &mut World, view: usize) -> Result<(), CommandError> {
        let window = self.aim(world, view)?;
        let index = self.filmed().count() - 1;
        let camera = self.camera.expect("there are views");
        let target = world.get::<RenderTarget>(camera).expect("made with one");
        let target = target.clone();
        (world.spawn(Screenshot(target))).observe(
            move |captured: On<ScreenshotCaptured>, mut reels: Query<&mut Reel>| {
                // Without its camera the film was given up.
                let Ok(mut reel) = reels.get_mut(camera) else {
                    return;
                };
                let image = &captured.image;
                let (cut, pixels) = cut(image.data.as_deref().unwrap_or_default(), image.size());
                reel.0.push(Shot {
                    view,
                    index,
                    window,
                    cut,
                    pixels,
                });
            },
        );
        Ok(())
    }

    /// Finds the frame of each view, and writes the pictures in it.
    fn develop(&mut self, shots: Vec<Shot>) -> Result<(), CommandError> {
        /// Around all that is seen, as a share of it.
        const ROOM: f32 = 0.05;
        let canvas = (self.size * FINER).as_vec2();
        for (at, view) in self.views.iter_mut().enumerate() {
            if matches!(view.lens, Lens::Deep(_)) {
                continue;
            }
            let own = shots.iter().filter(|shot| shot.view == at);
            let covered = own
                .clone()
                .filter(|shot| !shot.pixels.is_empty())
                .map(|shot| {
                    let pixel = shot.window.size() / canvas;
                    Rect {
                        min: shot.window.min + shot.cut.min.as_vec2() * pixel,
                        max: shot.window.min + shot.cut.max.as_vec2() * pixel,
                    }
                });
            // One that nobody sees has pictures of nothing.
            let around = (covered.reduce(|a, b| a.union(b)))
                .or_else(|| own.map(|shot| shot.window).reduce(|a, b| a.union(b)))
                .expect("each view has pictures");
            let room = around.size().max_element() * ROOM;
            view.frame = widened(around.inflate(room), self.size);
        }
        shots.par_iter().try_for_each(|shot| {
            let view = &self.views[shot.view];
            let path = self
                .path
                .join(&view.name)
                .join(format!("{:04}.png", shot.index));
            let picture = shot.framed(view.frame, self.size);
            picture.save(&path).map_err(|error| failed(&path, error))
        })
    }

    /// What a view sees of the scene: from nearer, if a wall is between.
    fn sight(&self, view: &Eye, origin: Vec3) -> Sight {
        /// So much of the scene is before the figure, in metres.
        const BEFORE: f32 = 1.0;
        const FAR: f32 = 1000.0;
        let mut pose = view.pose;
        pose.translation -= origin;
        let projection = match &view.lens {
            Lens::Deep(projection) => projection.clone(),
            Lens::Flat => {
                let at = view.frame.center();
                pose.translation +=
                    pose.right() * at.x - pose.up() * at.y - pose.back() * (view.near - BEFORE);
                flat(view.frame, FAR)
            }
        };
        Sight::of(pose, projection, self.size.as_vec2())
    }

    fn scene(&self, world: &mut World, view: usize) -> Result<Step, CommandError> {
        let own = &self.views[view];
        let sight = self.sight(own, world.resource::<Origin>().0);
        let path = self.path.join(&own.name).join("scene.png");
        let picture = Picture::of(world, path, sight)?;
        // One way of looking sees one point of the sky, and has no far and near for a haze.
        if matches!(own.lens, Lens::Flat) {
            world.entity_mut(picture.camera).insert(Alone);
        }
        Ok(Step::Scene { view, picture })
    }

    fn write(&self) -> Result<(), CommandError> {
        let views = self.views.iter().map(|view| {
            let sight = self.sight(view, Vec3::ZERO);
            Seen {
                name: &view.name,
                clip_from_world: sight.clip_from_world().to_cols_array(),
                eye: sight.pose.translation.into(),
            }
        });
        let files = [
            ("film.json", views.collect(), self.filmed().collect()),
            ("bones.json", Vec::new(), self.frames.iter().collect()),
        ];
        for (name, views, frames) in files {
            let written = Written {
                version: 1,
                hz: TICK_HZ,
                size: self.size.into(),
                views,
                bones: &self.named,
                frames,
            };
            let path = self.path.join(name);
            let text = serde_json::to_vec(&written).expect("numbers and names");
            fs::write(&path, text).map_err(|error| failed(&path, error))?;
        }
        Ok(())
    }
}

fn failed(path: &Path, error: impl std::fmt::Display) -> CommandError {
    CommandError::File(format!("{}: {error}", path.display()))
}

/// Makes a directory for pictures, without those of an earlier film, which may have had more.
fn clear(directory: &Path) -> std::io::Result<()> {
    fs::create_dir_all(directory)?;
    for file in fs::read_dir(directory)? {
        let path = file?.path();
        let is_number = |name: &str| name.len() == 4 && name.bytes().all(|c| c.is_ascii_digit());
        let is_ours = (path.file_stem().and_then(|name| name.to_str())).is_some_and(is_number);
        if is_ours && path.extension().is_some_and(|ending| ending == "png") {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

/// The least rect of the picture's shape around another.
fn widened(around: Rect, size: UVec2) -> Rect {
    let size = size.as_vec2();
    let scale = (around.size() / size).max_element();
    Rect::from_center_size(around.center(), size * scale)
}

/// Without perspective, from the camera's place on.
fn flat(window: Rect, far: f32) -> Projection {
    Projection::Orthographic(OrthographicProjection {
        near: 0.0,
        far,
        scaling_mode: ScalingMode::Fixed {
            width: window.width(),
            height: window.height(),
        },
        ..OrthographicProjection::default_3d()
    })
}

/// The part of a picture with something on it.
fn cut(data: &[u8], size: UVec2) -> (URect, Vec<[u8; 4]>) {
    let (pixels, _) = data.as_chunks::<4>();
    let mut on = URect::EMPTY;
    for (row, y) in pixels.chunks_exact(size.x as usize).zip(0..) {
        let first = row.iter().position(|pixel| pixel[3] > 0);
        let last = row.iter().rposition(|pixel| pixel[3] > 0);
        if let Some((first, last)) = first.zip(last) {
            on = on.union(URect::new(first as u32, y, last as u32 + 1, y + 1));
        }
    }
    if on.is_empty() {
        return (URect::EMPTY, Vec::new());
    }
    let rows = (on.min.y..on.max.y).flat_map(|y| {
        let from = (y * size.x) as usize;
        &pixels[from + on.min.x as usize..from + on.max.x as usize]
    });
    (on, rows.copied().collect())
}

impl Shot {
    /// The same in another frame: each pixel is the mean of what it covers.
    fn framed(&self, frame: Rect, size: UVec2) -> RgbaImage {
        let canvas = (size * FINER).as_vec2();
        let pixel = self.window.size() / canvas;
        // A pixel of the new picture, in those of the old, and where the first one is.
        let step = frame.size() / size.as_vec2() / pixel;
        let first = (frame.min - self.window.min) / pixel - self.cut.min.as_vec2();
        let wide = self.cut.width() as usize;
        let light: [f32; 256] =
            std::array::from_fn(|value| Srgba::gamma_function(value as f32 / 255.0));
        // The old pixels under a new one, each with how much of it is.
        let under = |from: f32, step: f32, count: u32| {
            let (from, to) = (
                from.clamp(0.0, count as f32),
                (from + step).clamp(0.0, count as f32),
            );
            (from as usize..to.ceil() as usize)
                .map(move |at| (at, to.min(at as f32 + 1.0) - from.max(at as f32)))
        };
        RgbaImage::from_fn(size.x, size.y, |x, y| {
            let at = first + uvec2(x, y).as_vec2() * step;
            let (mut color, mut alpha) = (Vec3::ZERO, 0.0);
            for (y, high) in under(at.y, step.y, self.cut.height()) {
                for (x, broad) in under(at.x, step.x, self.cut.width()) {
                    let [r, g, b, a] = self.pixels[y * wide + x];
                    if a > 0 {
                        let share = high * broad;
                        color += Vec3::from([r, g, b].map(|c| light[c as usize])) * share;
                        alpha += f32::from(a) / 255.0 * share;
                    }
                }
            }
            if alpha <= 0.0 {
                return Rgba([0; 4]);
            }
            let [r, g, b] = (color / alpha).to_array();
            let alpha = (alpha / step.element_product()).min(1.0);
            Rgba(Srgba::from(LinearRgba::new(r, g, b, alpha)).to_u8_array())
        })
    }
}
