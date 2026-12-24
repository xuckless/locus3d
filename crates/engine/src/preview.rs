//! Pictures of files, for whoever looks for a model or a scene. Each is drawn by an engine process of its own, so the open
//! scene knows nothing of it, one after the other. They are a cache in the project's `.locus`, which may be deleted at any
//! time: a picture is named after what is in its file and in those that belong to it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use locus_protocol::{Command as Ask, CommandError, Components, Id, Viewpoint};
use serde_json::json;

use crate::execute::{Answer, Inbox};
use crate::ids::owner;
use crate::script::{Project, Script, inside};
use crate::shape::Lens;
use crate::{cameras, effect, look, material, model};

/// How wide and high a picture is.
const SIZE: u32 = 256;
/// To be raised when the same file looks different.
const VERSION: u32 = 1;
/// The argument that has an engine draw one; the picture's path and the file follow.
pub const ARGUMENT: &str = "--preview";
/// What the drawing process says before the reason when it fails.
const FAILED: &str = "no picture: ";
/// A driver that hangs must not keep the pictures after this one waiting.
const LONGEST: Duration = Duration::from_secs(120);

/// The engine's own program.
#[derive(Resource, Clone)]
pub struct Program(pub PathBuf);

type Made = Result<PathBuf, String>;

struct Order {
    program: Program,
    project: PathBuf,
    file: String,
}

#[derive(Resource)]
struct Previews {
    orders: Sender<Order>,
    made: Mutex<Receiver<(String, Made)>>,
    /// Those that a command waits for, by file; `None` until it is there.
    asked: BTreeMap<String, Option<Made>>,
}

pub fn plugin(app: &mut App) {
    let (orders, asked) = channel::<Order>();
    let (tell, made) = channel();
    // Ends with the engine, which has the other end.
    thread::spawn(move || {
        for order in asked {
            let made = picture_of(&order);
            if tell.send((order.file, made)).is_err() {
                return;
            }
        }
    });
    app.insert_resource(Previews {
        orders,
        made: Mutex::new(made),
        asked: BTreeMap::new(),
    });
    // By this name it is found also when a newer build has taken its place.
    let program = match cfg!(any(target_os = "linux", target_os = "android")) {
        true => Ok("/proc/self/exe".into()),
        false => std::env::current_exe(),
    };
    app.insert_resource(Program(program.unwrap_or_default()));
}

/// Whether `take` has an answer. Has the picture made if nobody asked for it yet.
pub fn ready(world: &mut World, file: &str) -> bool {
    let (Project(project), program) = (world.resource(), world.resource::<Program>());
    let order = Order {
        program: program.clone(),
        project: project.clone(),
        file: file.into(),
    };
    let mut previews = world.resource_mut::<Previews>();
    let Previews {
        orders,
        made,
        asked,
    } = &mut *previews;
    let made = made.get_mut().expect("nobody panics with it").try_iter();
    asked.extend(made.map(|(file, made)| (file, Some(made))));
    match asked.get(file) {
        Some(made) => made.is_some(),
        None => {
            asked.insert(file.into(), None);
            orders.send(order).expect("it takes orders while we live");
            false
        }
    }
}

pub fn take(world: &mut World, file: &str) -> Result<PathBuf, CommandError> {
    let made = world.resource_mut::<Previews>().asked.remove(file);
    let made = made.flatten().expect("asked for when it is ready");
    made.map_err(|error| CommandError::File(format!("{file}: {error}")))
}

fn is_scene(file: &str) -> bool {
    file.ends_with(".bsn")
}

/// The files that a scene, a model or a material shows beside itself, by their paths in the project.
fn beside(file: &str, bytes: &[u8]) -> Vec<String> {
    if model::is_gltf(file) {
        return locus_cook::beside(file, bytes).unwrap_or_default();
    }
    let text = String::from_utf8_lossy(bytes);
    let quoted = text.split('"').skip(1).step_by(2);
    let named = quoted.filter_map(|path| {
        let path = path.split_once('#').map_or(path, |(path, _)| path);
        // What materials, terrains and skies are made of.
        const PARTS: [&str; 9] = [
            material::ENDING,
            effect::ENDING,
            ".png",
            ".raw",
            ".r16",
            ".jpg",
            ".jpeg",
            ".hdr",
            ".exr",
        ];
        if PARTS.iter().any(|end| path.ends_with(end)) && inside(Path::new(path)) {
            return Some(format!("{}{path}", model::ASSETS));
        }
        match model::is_gltf(path) {
            true => Some(model::name_of(path)),
            false => is_scene(path).then(|| path.to_owned()),
        }
    });
    named.collect()
}

/// The picture of a file as it is now, made if there is none.
fn picture_of(order: &Order) -> Made {
    let Order {
        program: Program(program),
        project,
        file,
    } = order;
    let drawable = is_scene(file)
        || model::is_gltf(file)
        || [material::ENDING, effect::ENDING]
            .iter()
            .any(|end| file.ends_with(end));
    if !drawable || !inside(Path::new(file)) {
        return Err("there are pictures of scenes, models, materials (.material.json) and effects (.effect.json), by their path in the project, such as \"assets/models/tree.glb\"".into());
    }
    let mut hash = blake3::Hasher::new();
    hash.update(&[VERSION, SIZE].map(u32::to_le_bytes).concat());
    let mut left = vec![file.clone()];
    let mut seen = BTreeSet::new();
    while let Some(part) = left.pop() {
        if !seen.insert(part.clone()) {
            continue;
        }
        match fs::read(project.join(&part)) {
            Ok(bytes) => {
                hash.update(&bytes.len().to_le_bytes());
                hash.update(&bytes);
                left.extend(beside(&part, &bytes));
            }
            Err(error) if part == *file => return Err(error.to_string()),
            // The picture is made without it, and anew once it is there.
            Err(_) => drop(hash.update(b"none")),
        }
    }
    let directory = project.join(".locus/previews").join(file);
    let picture = directory.join(&hash.finalize().to_hex()[..32]);
    let picture = picture.with_extension("png");
    if picture.exists() {
        return Ok(picture);
    }
    let failed = |error: std::io::Error| format!("{}: {error}", picture.display());
    fs::create_dir_all(&directory).map_err(failed)?;
    let new = picture.with_extension("new");
    let drawn = Command::new(program)
        .arg(ARGUMENT)
        .args([new.as_os_str(), file.as_ref()])
        .current_dir(project)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .output()
        .map_err(|error| format!("{} can't be run: {error}", program.display()))?;
    if !drawn.status.success() {
        let said = String::from_utf8_lossy(&drawn.stderr);
        let why = said.lines().find_map(|line| line.strip_prefix(FAILED));
        return Err(match why {
            Some(why) => why.into(),
            None => format!("the engine that draws it ended with {}", drawn.status),
        });
    }
    // Those of the file's earlier versions.
    for old in fs::read_dir(&directory).map_err(failed)?.flatten() {
        if old.path() != new {
            let _ = fs::remove_file(old.path());
        }
    }
    fs::rename(&new, &picture).map_err(failed)?;
    Ok(picture)
}

/// Makes of a new engine one that draws a file, says why if it can't, and ends.
#[derive(Resource)]
pub struct Drawing {
    path: PathBuf,
    /// It shows a single sphere, which leaves the corners of its box empty.
    is_ball: bool,
    /// It shows an effect, which gets so far.
    reach: Option<f32>,
    /// The file is open, and every place in it worked out.
    settled: Arc<AtomicBool>,
}

fn or_end(answer: Answer) {
    if let Err(error) = answer {
        end(&error.to_string());
    }
}

fn end(why: &str) -> ! {
    eprintln!("{FAILED}{why}");
    process::exit(1);
}

pub fn draw(app: &mut App, path: PathBuf, file: &str) {
    thread::spawn(|| {
        thread::sleep(LONGEST);
        end("it took too long");
    });
    let settled = Arc::new(AtomicBool::new(false));
    let effect = file
        .strip_prefix(model::ASSETS)
        .filter(|_| file.ends_with(effect::ENDING));
    let height = effect.and_then(|effect| effect::at_its_height(app.world(), effect));
    app.insert_resource(Drawing {
        path,
        is_ball: file.ends_with(material::ENDING),
        reach: height.map(|(reach, _)| reach),
        settled: settled.clone(),
    });
    let world = app.world_mut();
    let mut windows = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
    if let Ok(mut window) = windows.single_mut(world) {
        window.resolution.set_physical_resolution(SIZE, SIZE);
    }
    // Checking them can take minutes, and nothing of them is seen.
    app.add_observer(|script: On<Add<Script>>, mut commands: Commands| {
        commands.entity(script.entity).try_remove::<Script>();
    });
    let inbox = app.world().resource::<Inbox>().clone();
    let spawn = |components| Ask::Spawn {
        components: Components::from(components),
        parent: None,
    };
    let show = match file.strip_prefix(model::ASSETS) {
        Some(model) if model::is_gltf(file) => spawn([("Model".into(), json!(model))].into()),
        Some(effect) if effect.ends_with(effect::ENDING) => {
            spawn([("Effect".into(), json!({"file": effect}))].into())
        }
        Some(material) if !is_scene(file) => spawn(BTreeMap::from([
            ("Shape".into(), json!({"Sphere": {"radius": 0.5}})),
            ("Material".into(), json!({"file": material})),
        ])),
        _ => Ask::Open { path: file.into() },
    };
    inbox.push(0, show, None, Box::new(or_end));
    if let Some((_, ticks)) = height {
        inbox.push(0, Ask::Pause {}, None, Box::new(or_end));
        inbox.push(0, Ask::Step { ticks }, None, Box::new(or_end));
    }
    // Any command that waits for the places.
    let wait = Ask::Look {
        from: None,
        camera: None,
    };
    let answered = move |_| settled.store(true, Ordering::Relaxed);
    inbox.push(0, wait, None, Box::new(answered));
    app.add_systems(
        Update,
        aim.run_if(|drawing: Option<Res<Drawing>>| {
            drawing.is_some_and(|drawing| drawing.settled.load(Ordering::Relaxed))
        }),
    );
}

/// Takes the picture: by the scene's own camera and light, or by some that show all of it.
fn aim(world: &mut World) {
    let drawing: Drawing = world.remove_resource().expect("run only with one");
    type Lights = Or<(With<DirectionalLight>, With<PointLight>, With<SpotLight>)>;
    if world
        .query_filtered::<(), Lights>()
        .iter(world)
        .next()
        .is_none()
    {
        world.spawn((
            DirectionalLight {
                shadow_maps_enabled: true,
                ..default()
            },
            Transform::from_xyz(-2.0, 4.0, -3.0).looking_at(Vec3::ZERO, Vec3::Y),
        ));
    }
    let from = match (cameras::scene_camera(world), drawing.reach) {
        (Some(_), _) => None,
        // Most go up.
        (None, Some(reach)) => Some(all_of(Vec3::Y * reach / 2.0, reach * 0.55)),
        (None, None) => Some(whole(world, drawing.is_ball)),
    };
    let inbox = world.resource::<Inbox>().clone();
    let path = drawing.path;
    inbox.push(
        0,
        Ask::Screenshot {
            path,
            from,
            camera: None,
        },
        None,
        Box::new(or_end),
    );
    inbox.push(0, Ask::Quit {}, None, Box::new(|_| {}));
}

/// From where all that is there to see is seen, from its front, which is -Z, and a little from above.
fn whole(world: &mut World, is_ball: bool) -> Viewpoint {
    let mut meshes = world.query_filtered::<Entity, With<Mesh3d>>();
    let meshes: Vec<Entity> = meshes.iter(world).collect();
    let ids: BTreeSet<Id> = (meshes.into_iter())
        .filter_map(|mesh| owner(world, mesh))
        .collect();
    let ids: Vec<Id> = ids.into_iter().collect();
    let Ok((min, max)) = look::bounds(world, &ids) else {
        end("there is nothing to see in it");
    };
    let middle = min.midpoint(max);
    let radius = match is_ball {
        true => (max - min).max_element() / 2.0,
        false => min.distance(max) / 2.0,
    };
    all_of(middle, radius)
}

fn all_of(middle: Vec3, radius: f32) -> Viewpoint {
    const FROM: Vec3 = Vec3::new(0.5, 0.4, -1.0);
    let half = Lens::default().fov.to_radians() / 2.0;
    let eye = middle + FROM.normalize() * radius.max(0.05) / half.sin();
    Viewpoint {
        eye: eye.into(),
        at: middle.into(),
    }
}
