//! A large world in cells: of what stands below a `Cells` only what is near to somebody is in the engine. The rest is in
//! files, one a cell, or, changed and not saved, in memory.
//!
//! A cell is an entity like any other, with what is in it below. So places in it are small numbers and exact however far it is
//! from the middle, and references, undo and commands know no cells: whoever names an entity that is away has its cell
//! fetched. Unreal's World Partition is the model.

pub mod far;
mod picture;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use bevy_transform_interpolation::{RotationEasingState, TranslationEasingState};
use locus_protocol::{Command, CommandError, Id, Level, Mode};
use rayon::prelude::*;
use serde_json::json;

use crate::author::Authored;
use crate::bones::Bones;
use crate::cameras::{self, place};
use crate::character::Character;
use crate::edit::{self, History, Ready, Record, Records, Saved};
use crate::ids::{Ids, SceneId};
use crate::instance::{self, Placed, Source as Reading, Templates};
use crate::look::Selection;
use crate::mode::{self, Game};
use crate::origin::{self, Origin};
use crate::scene::{self, SceneFile};
use crate::script::Project;
use crate::{replay, server};

/// A world too large to have all of it there at once. What stands directly below this entity is kept in square cells, each
/// in a file beside the scene's. Only those near to the camera and to the characters that stand elsewhere are there.
#[derive(Component, Reflect, Clone, Debug)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform, Visibility)]
pub struct Cells {
    /// Of a cell along X and Z, in whole metres. It can't be changed once there are cells.
    pub size: f32,
    /// Cells that come nearer than this are loaded, in metres.
    pub reach: f32,
}

impl Default for Cells {
    fn default() -> Self {
        Self {
            size: 64.0,
            reach: 200.0,
        }
    }
}

pub fn check_cells(cells: &mut Cells) -> Result<(), String> {
    cells.size = cells.size.round();
    if !(8.0..=4096.0).contains(&cells.size) {
        return Err("the `size` of a cell is from 8 to 4096 metres".into());
    }
    if !(cells.reach > 0.0 && cells.reach.is_finite()) {
        return Err("`reach` is above zero, in metres".into());
    }
    Ok(())
}

/// One cell, right below the `Cells`: its middle is `size` times these from there. The engine makes them.
#[derive(Component, Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform, Visibility)]
pub struct Cell {
    pub x: i32,
    pub z: i32,
}

/// Which cell of which `Cells`.
type Spot = (Id, [i32; 2]);

/// How to read a cell that is not there.
#[derive(Clone)]
enum Source {
    File,
    Memory(Arc<Records>),
}

#[derive(Clone)]
struct Known {
    id: Id,
    /// All that are in it, itself among them, lowest first.
    ids: Arc<[Id]>,
    source: Source,
}

/// Every cell there is, as it was when it was last put away.
#[derive(Clone, Default)]
pub struct Store {
    /// Another one for each time that a scene is opened: its files may be others then.
    opened: Arc<()>,
    /// Of the files.
    directory: PathBuf,
    cells: BTreeMap<Spot, Known>,
    files: BTreeSet<Spot>,
}

enum State {
    Coming(Task<Result<Read, String>>),
    /// Its entities are made, some in each frame.
    Entering(Read),
    /// With what it was made from.
    Here(Option<Arc<Records>>),
    /// Its file can't be read.
    Broken,
}

struct Read {
    cell: Id,
    records: Arc<Records>,
    templates: Templates,
    /// The entities that are not made yet.
    ready: VecDeque<Vec<Ready>>,
}

#[derive(Resource, Default)]
pub struct Streamed {
    store: Store,
    /// Those that are not away.
    states: BTreeMap<Spot, State>,
    /// From where in the world a command looked last while editing.
    seen_from: Option<Vec3>,
    /// What edits changed since the scene was shown or saved.
    touched: BTreeSet<Id>,
}

/// What `stream` waits for.
#[derive(Clone, Copy, PartialEq)]
enum Wait {
    Nothing,
    /// For the ground under somebody's feet.
    Near,
    /// For all that is to be there, so that a playtest repeats.
    All,
}

pub fn plugin(app: &mut App) {
    far::plugin(app);
    picture::plugin(app);
    app.init_resource::<Streamed>().add_systems(
        PreUpdate,
        (|world: &mut World| {
            let first = lookers(world)[0];
            origin::follow(world, first);
            stream(world, Wait::Nothing);
        })
        .run_if(|game: Res<Game>| game.mode() == Mode::Edit)
        .before(crate::execute::work),
    );
}

/// At the start of a tick.
pub fn tick(world: &mut World) {
    let first = lookers(world)[0];
    origin::follow(world, first);
    stream(
        world,
        match world.resource::<Game>().mode() {
            Mode::Playing if replay::is_on(world) => Wait::All,
            Mode::Paused => Wait::All,
            Mode::Playing | Mode::Edit => Wait::Near,
        },
    );
}

impl Cell {
    fn key(self) -> [i32; 2] {
        [self.x, self.z]
    }

    /// Its middle, from the `Cells`.
    fn middle([x, z]: [i32; 2], size: f32) -> Vec3 {
        vec3(x as f32 * size, 0.0, z as f32 * size)
    }

    /// The one at a place.
    fn at(place: Vec3, size: f32) -> [i32; 2] {
        [place.x, place.z].map(|along| (along / size).round() as i32)
    }

    /// Of the cell at `key`, as it is made.
    pub fn record(cells: Id, key: [i32; 2], size: f32) -> Record {
        let [x, z] = key;
        let middle = Self::middle(key, size);
        Record {
            parent: Some(cells),
            components: [
                ("Cell".into(), json!({"x": x, "z": z})),
                (
                    "Transform".into(),
                    json!({"translation": [middle.x, middle.y, middle.z]}),
                ),
            ]
            .into(),
        }
    }

    /// Where something in the cell at `key` belongs: its cell, and its place there. `None` if it stays.
    pub fn move_on(key: [i32; 2], place: Vec3, size: f32) -> Option<([i32; 2], Vec3)> {
        // One on the border does not go to and fro.
        const SLACK: f32 = 1.01;
        if place.xz().abs().max_element() <= size / 2.0 * SLACK {
            return None;
        }
        let from = Self::middle(key, size) + place;
        let to = Self::at(from, size);
        Some((to, from - Self::middle(to, size)))
    }
}

impl Store {
    /// All that is in cells which are not as in their files.
    pub fn in_memory(&self) -> impl Iterator<Item = &Option<Saved>> {
        let cells = self.cells.values().filter_map(|known| match &known.source {
            Source::Memory(records) => Some(records),
            Source::File => None,
        });
        cells.flat_map(|records| records.values())
    }

    /// The cells of a scene's file, with the first id that none in them has.
    pub fn of(scene: &Path) -> Result<(Self, u64), String> {
        let directory = scene.with_extension("cells");
        let mut store = Self {
            directory: directory.clone(),
            ..default()
        };
        let below = |directory: &Path| -> Vec<(String, PathBuf)> {
            let entries = fs::read_dir(directory).into_iter().flatten().flatten();
            entries
                .filter_map(|entry| {
                    let path = entry.path();
                    Some((path.file_stem()?.to_str()?.to_owned(), path))
                })
                .collect()
        };
        let mut files = Vec::new();
        for (cells, directory) in below(&directory) {
            let Ok(cells) = cells.parse() else { continue };
            for (name, path) in below(&directory) {
                let key = name.split_once('_');
                let key = key.and_then(|(x, z)| Some([x.parse().ok()?, z.parse().ok()?]));
                if let Some(key) = key.filter(|_| path.extension().is_some_and(|end| end == "bsn"))
                {
                    files.push(((Id(cells), key), path));
                }
            }
        }
        // Only for the ids: what is in them is read when they are needed.
        let known: Vec<(Spot, Known)> = files
            .into_par_iter()
            .map(|(spot, path)| {
                let wrong = |error: String| format!("{}: {error}", path.display());
                let text = fs::read_to_string(&path).map_err(|error| wrong(error.to_string()))?;
                let mut ids: Vec<Id> = (text.split("locus::Id(").skip(1))
                    .filter_map(|rest| rest.split_once(')')?.0.trim().parse().ok())
                    .map(Id)
                    .collect();
                let id = *(ids.first()).ok_or_else(|| wrong("no entity in it has an id".into()))?;
                ids.sort_unstable();
                Ok((
                    spot,
                    Known {
                        id,
                        ids: ids.into(),
                        source: Source::File,
                    },
                ))
            })
            .collect::<Result<_, String>>()?;
        let mut seen: BTreeMap<Id, Spot> = BTreeMap::new();
        for (spot, known) in &known {
            for id in known.ids.iter() {
                if let Some(other) = seen.insert(*id, *spot) {
                    return Err(format!(
                        "the id {} is in {} and in {}: give one of them another",
                        id.0,
                        store.path(other).display(),
                        store.path(*spot).display()
                    ));
                }
            }
        }
        let mut own = seen.into_keys().filter(|id| !id.is_inner());
        let next = own.next_back().map_or(0, |last| last.0 + 1);
        store.files = known.iter().map(|(spot, _)| *spot).collect();
        store.cells = known.into_iter().collect();
        Ok((store, next))
    }

    fn path(&self, (cells, [x, z]): Spot) -> PathBuf {
        (self.directory.join(cells.0.to_string())).join(format!("{x}_{z}.bsn"))
    }

    /// Writes what is not in the files of a scene yet, and takes away those of cells that are gone.
    pub fn save(&mut self, scene: &Path, world: &World) -> Result<(), CommandError> {
        let old = self.clone();
        self.directory = scene.with_extension("cells");
        let is_new = self.directory != old.directory;
        let registry = world.resource::<AppTypeRegistry>().read();
        for (spot, known) in &mut self.cells {
            let path = old.with(&self.directory).path(*spot);
            let failed = |error: String| scene::file_error(&path, error);
            let make_room = || fs::create_dir_all(path.parent().expect("it is in a directory"));
            match &known.source {
                Source::File if !is_new => {}
                Source::File => {
                    (make_room().and_then(|()| fs::copy(old.path(*spot), &path)))
                        .map_err(|error| failed(error.to_string()))?;
                }
                // Nothing in it.
                Source::Memory(records) if records.len() == 1 => {
                    self.files.remove(spot);
                    if !is_new && old.files.contains(spot) {
                        fs::remove_file(&path).map_err(|error| failed(error.to_string()))?;
                    }
                    continue;
                }
                Source::Memory(records) => {
                    let mut records = Records::clone(records);
                    if let Some(Some(Saved::Own(cell))) = records.get_mut(&known.id) {
                        cell.parent = None;
                    }
                    let text =
                        scene::to_text(&records, world.resource(), &registry).map_err(failed)?;
                    (make_room().and_then(|()| scene::write_whole(&path, text)))
                        .map_err(|error| failed(error.to_string()))?;
                    known.source = Source::File;
                }
            }
            self.files.insert(*spot);
        }
        let gone: Vec<Spot> = (self.files.iter().copied())
            .filter(|spot| !self.cells.contains_key(spot))
            .collect();
        for spot in gone {
            self.files.remove(&spot);
            if !is_new {
                let path = self.path(spot);
                fs::remove_file(&path).map_err(|error| scene::file_error(&path, error))?;
            }
        }
        Ok(())
    }

    fn with(&self, directory: &Path) -> Self {
        Self {
            directory: directory.into(),
            ..default()
        }
    }

    /// The cell that an entity is in.
    fn spot_of(&self, id: Id) -> Option<Spot> {
        self.spot_among(id, |_| true)
    }

    fn spot_among(&self, id: Id, counts: impl Fn(&Spot) -> bool) -> Option<Spot> {
        let mut cells = self.cells.iter();
        let found =
            cells.find(|(spot, known)| known.ids.binary_search(&id).is_ok() && counts(spot));
        found.map(|(spot, _)| *spot)
    }

    fn of_cells(&self, cells: Id) -> impl Iterator<Item = &Spot> {
        let all = (cells, [i32::MIN; 2])..=(cells, [i32::MAX; 2]);
        self.cells.range(all).map(|(spot, _)| spot)
    }
}

/// All that reading a cell takes, for another thread.
struct Reader {
    project: PathBuf,
    kinds: Authored,
    registry: AppTypeRegistry,
    assets: AssetServer,
    templates: Templates,
    scene: Option<String>,
    path: PathBuf,
    spot: Spot,
    known: Known,
}

impl Reader {
    /// Of one that the `store` knows.
    fn new(world: &World, store: &Store, spot: Spot) -> Self {
        let project = world.resource::<Project>().0.clone();
        let scene = world.resource::<SceneFile>().0.as_ref();
        Self {
            scene: scene.and_then(|scene| instance::name_in(&project, scene)),
            project,
            kinds: world.resource::<Authored>().clone(),
            registry: world.resource::<AppTypeRegistry>().clone(),
            assets: world.resource::<AssetServer>().clone(),
            templates: world.resource::<Templates>().clone(),
            path: store.path(spot),
            spot,
            known: store.cells[&spot].clone(),
        }
    }

    fn records(&self) -> Result<Arc<Records>, String> {
        let registry = self.registry.read();
        Ok(match &self.known.source {
            Source::Memory(records) => records.clone(),
            Source::File => {
                let text = fs::read_to_string(&self.path).map_err(|error| error.to_string())?;
                let mut records = scene::from_text(&text, &self.kinds, &registry, 0)?;
                if !(records.keys()).eq(self.known.ids.iter()) {
                    return Err(
                        "it has changed since the scene was opened, or an entity in it has no id"
                            .into(),
                    );
                }
                let (cells, [x, z]) = self.spot;
                match records.get_mut(&self.known.id) {
                    Some(Some(Saved::Own(cell)))
                        if cell.components.get("Cell") == Some(&json!({"x": x, "z": z})) =>
                    {
                        cell.parent = Some(cells);
                    }
                    _ => {
                        return Err(format!(
                            "its first entity has no Cell with x {x} and z {z}, as its name says"
                        ));
                    }
                }
                Arc::new(records)
            }
        })
    }

    /// What is in the cell, and all of its entities in full.
    fn place(&mut self) -> Result<(Arc<Records>, BTreeMap<Id, Placed>), String> {
        let records = self.records()?;
        let registry = self.registry.read();
        let source = Reading {
            project: &self.project,
            kinds: &self.kinds,
            registry: &registry,
            assets: &self.assets,
        };
        (self.templates).need_all(&records, self.scene.as_deref(), source)?;
        let placed = (self.templates).place(&records, |_| None, |_, _| false);
        Ok((records, placed))
    }

    fn read(mut self) -> Result<Read, String> {
        let (records, placed) = self.place()?;
        Ok(Read {
            cell: self.known.id,
            ready: edit::prepare(placed, self.known.id, &self.kinds, &self.registry.read()),
            records,
            templates: self.templates,
        })
    }
}

/// Whether an entity is a cell or in one.
pub fn is_in_cell(world: &World, entity: Entity) -> bool {
    let above = |entity: &Entity| world.get::<ChildOf>(*entity).map(ChildOf::parent);
    std::iter::successors(Some(entity), above).any(|entity| world.get::<Cell>(entity).is_some())
}

/// The `Cells` of the scene, and where each is.
fn grids(world: &mut World) -> Vec<(Id, Cells, GlobalTransform)> {
    let mut grids = world.query::<(Entity, &SceneId, &Cells)>();
    let grids: Vec<_> = (grids.iter(world))
        // One in an instance has its cells beside a file that is not open.
        .filter(|(_, id, _)| !id.0.is_inner())
        .map(|(entity, id, cells)| (entity, id.0, cells.clone()))
        .collect();
    (grids.into_iter())
        .map(|(entity, id, cells)| (id, cells, place(world, entity)))
        .collect()
}

/// Where somebody is for whom there has to be a world, the camera first. There is always one.
fn lookers(world: &mut World) -> Vec<Vec3> {
    let eye = cameras::eye_in_use(world);
    let camera = eye.or_else(|| cameras::scene_camera(world));
    let mut lookers: Vec<Entity> = camera.into_iter().collect();
    if world.resource::<Game>().mode() != Mode::Edit {
        let mut characters = world.query_filtered::<Entity, (With<Character>, With<SceneId>)>();
        let characters: Vec<Entity> = characters.iter(world).collect();
        // Those in a cell come and go with it.
        lookers.extend(
            characters
                .into_iter()
                .filter(|entity| !is_in_cell(world, *entity)),
        );
    }
    let mut from: Vec<Vec3> = (lookers.into_iter())
        .map(|entity| place(world, entity).translation())
        .collect();
    if world.resource::<Game>().mode() == Mode::Edit {
        let seen_from = world.resource::<Streamed>().seen_from;
        if let Some(at) = seen_from {
            let at = at - world.resource::<Origin>().0;
            // Where nobody is but who sends commands, that counts first.
            let place = if eye.is_some() { from.len() } else { 0 };
            from.insert(place, at);
        }
    }
    if from.is_empty() {
        from.push(Vec3::ZERO);
    }
    from
}

/// From where the scene is seen: where a picture is being taken, and where its camera is.
pub fn eyes(world: &mut World) -> Vec<Vec3> {
    let also = world.resource::<crate::afar::Gallery>().also;
    let also = also.map(|at| at - world.resource::<Origin>().0);
    also.into_iter().chain([lookers(world)[0]]).collect()
}

/// Takes note of the cells that edits made and took away.
fn adopt(world: &mut World) {
    let mut cells = world.query::<(&SceneId, &Cell, &ChildOf)>();
    let there: BTreeMap<Spot, Id> = (cells.iter(world))
        .filter_map(|(id, cell, child)| {
            let cells = world.get::<SceneId>(child.parent())?.0;
            Some(((cells, cell.key()), id.0))
        })
        .collect();
    let mut streamed = world.resource_mut::<Streamed>();
    let Streamed { store, states, .. } = &mut *streamed;
    states.retain(|spot, state| {
        let is_made = matches!(state, State::Entering(_) | State::Here(_));
        let stays = !is_made || there.contains_key(spot);
        if !stays {
            store.cells.remove(spot);
        }
        stays
    });
    for (spot, id) in there {
        states.entry(spot).or_insert_with(|| {
            store.cells.insert(
                spot,
                Known {
                    id,
                    ids: [id].into(),
                    source: Source::Memory(default()),
                },
            );
            State::Here(None)
        });
    }
}

/// Brings the cells that somebody is near to and puts the others away. Whether all are there that should be.
fn stream(world: &mut World, wait: Wait) -> bool {
    /// So many are read at once: the nearest, though somebody moves on.
    const AT_ONCE: usize = 8;
    let grids = grids(world);
    if grids.is_empty() {
        return true;
    }
    adopt(world);
    let lookers = lookers(world);
    let pinned = pinned(world);
    let mut wanted = Vec::new();
    let mut left = Vec::new();
    let streamed = world.resource::<Streamed>();
    for (id, cells, place) in grids {
        let from = place.affine().inverse();
        let from: Vec<Vec3> = lookers
            .iter()
            .map(|at| from.transform_point3(*at))
            .collect();
        for spot in streamed.store.of_cells(id) {
            let middle = Cell::middle(spot.1, cells.size).xz();
            let far = |at: &Vec3| {
                let beside = (at.xz() - middle).abs() - cells.size / 2.0;
                beside.max(Vec2::ZERO).length()
            };
            let far = from.iter().map(far).fold(f32::INFINITY, f32::min);
            let state = streamed.states.get(spot);
            if far <= cells.reach {
                if !matches!(
                    state,
                    Some(State::Entering(_) | State::Here(_) | State::Broken)
                ) {
                    let near = far <= cells.reach.min(cells.size) / 2.0;
                    wanted.push((far, near, *spot));
                }
            } else if far > cells.reach + cells.size / 2.0
                && matches!(state, Some(State::Here(_)))
                && !pinned.contains(spot)
            {
                left.push(*spot);
            }
        }
    }
    wanted.sort_by(|a, b| a.0.total_cmp(&b.0));

    let is_wanted = |spot: &Spot| wanted.iter().any(|(.., wanted)| wanted == spot);
    let mut streamed = world.resource_mut::<Streamed>();
    (streamed.states).retain(|spot, state| !matches!(state, State::Coming(_)) || is_wanted(spot));
    let reads = match wait {
        Wait::All => usize::MAX,
        Wait::Nothing | Wait::Near => AT_ONCE,
    };
    for (.., spot) in wanted.iter().take(reads) {
        begin(world, *spot);
    }
    if wait != Wait::All {
        // One a frame, as each takes its time.
        left.truncate(1);
    }
    for spot in left {
        put_away(world, spot);
    }
    let mut is_all = go_on(world, wait);
    if wait == Wait::All {
        // Not by distance, whose order could hang on the last digit.
        wanted.sort_by_key(|(.., spot)| *spot);
    }
    for (_, near, spot) in wanted {
        let must = wait == Wait::All || wait == Wait::Near && near;
        if must {
            fetch(world, spot);
            continue;
        }
        let mut streamed = world.resource_mut::<Streamed>();
        let read = match streamed.states.get_mut(&spot) {
            Some(State::Coming(task)) => block_on(poll_once(task)),
            _ => None,
        };
        if let Some(read) = read {
            enter(world, spot, read);
        }
        is_all = false;
    }
    is_all
}

/// The cells of what is selected: a person holds on to it.
fn pinned(world: &World) -> BTreeSet<Spot> {
    let ids = world.resource::<Ids>();
    let selected = world.resource::<Selection>().0.iter();
    let spot = |id: &Id| {
        let above = |entity: &Entity| world.get::<ChildOf>(*entity).map(ChildOf::parent);
        let mut above = std::iter::successors(ids.whole(*id), above);
        let cell = above.find(|entity| world.get::<Cell>(*entity).is_some())?;
        let grid = world.get::<SceneId>(world.get::<ChildOf>(cell)?.parent())?;
        Some((grid.0, world.get::<Cell>(cell)?.key()))
    };
    selected.filter_map(spot).collect()
}

fn begin(world: &mut World, spot: Spot) {
    if (world.resource::<Streamed>().states).contains_key(&spot) {
        return;
    }
    let reader = Reader::new(world, &world.resource::<Streamed>().store, spot);
    let task = AsyncComputeTaskPool::get().spawn(async move { reader.read() });
    let mut streamed = world.resource_mut::<Streamed>();
    streamed.states.insert(spot, State::Coming(task));
}

/// Has a cell there at once.
fn fetch(world: &mut World, spot: Spot) {
    let state = world.resource_mut::<Streamed>().states.remove(&spot);
    match state {
        Some(State::Coming(task)) => enter(world, spot, block_on(task)),
        None => {
            let read = Reader::new(world, &world.resource::<Streamed>().store, spot).read();
            enter(world, spot, read);
        }
        Some(state) => {
            (world.resource_mut::<Streamed>().states).insert(spot, state);
        }
    }
    make(world, spot, None);
}

/// Goes on with the cells whose entities are being made. Whether all are done.
fn go_on(world: &mut World, wait: Wait) -> bool {
    /// Of each frame.
    const SHARE: Duration = Duration::from_millis(2);
    let until = (wait != Wait::All).then(|| Instant::now() + SHARE);
    let states = &world.resource::<Streamed>().states;
    let entering = states
        .iter()
        .filter(|(_, state)| matches!(state, State::Entering(_)));
    let entering: Vec<Spot> = entering.map(|(spot, _)| *spot).collect();
    entering.into_iter().all(|spot| make(world, spot, until))
}

/// Makes at least one thing in a cell, and more until then, or all. Whether it is all there.
fn make(world: &mut World, spot: Spot, until: Option<Instant>) -> bool {
    let mut streamed = world.resource_mut::<Streamed>();
    let mut read = match streamed.states.remove(&spot) {
        Some(State::Entering(read)) => read,
        Some(state) => {
            streamed.states.insert(spot, state);
            return true;
        }
        None => return true,
    };
    let registry = world.resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    while let Some(group) = read.ready.pop_front() {
        for ready in group {
            edit::make(world, ready, &registry);
        }
        if until.is_some_and(|until| Instant::now() >= until) {
            break;
        }
    }
    let is_done = read.ready.is_empty();
    let state = match is_done {
        true => State::Here(Some(read.records)),
        false => State::Entering(read),
    };
    (world.resource_mut::<Streamed>().states).insert(spot, state);
    world.resource_mut::<History>().revision += 1;
    is_done
}

/// Takes over what was read of a cell, and makes its first entity.
fn enter(world: &mut World, spot: Spot, read: Result<Read, String>) {
    let state = match read {
        Err(error) => {
            let path = world.resource::<Streamed>().store.path(spot);
            let text = format!("{}: {error}. That cell stays away", path.display());
            server::say(world, Level::Error, "cells", text);
            State::Broken
        }
        Ok(mut read) => {
            let copy = std::mem::take(&mut read.templates);
            if !(world.resource_mut::<Templates>()).add_missing(copy) {
                // A file has changed meanwhile.
                let templates = world.resource::<Templates>();
                let made = templates.place(&read.records, |_| None, |_, _| false);
                let registry = world.resource::<AppTypeRegistry>().read();
                read.ready = edit::prepare(made, read.cell, world.resource(), &registry);
            }
            State::Entering(read)
        }
    };
    (world.resource_mut::<Streamed>().states).insert(spot, state);
    make(world, spot, Some(Instant::now()));
}

/// Notes what an edit changed. While nothing plays, all else is as it was.
pub fn touch<'a>(world: &mut World, ids: impl Iterator<Item = &'a Id>) {
    world.resource_mut::<Streamed>().touched.extend(ids);
}

/// All that is in a cell which is there, itself among them.
fn ids_in(world: &World, cell: Id) -> Vec<Id> {
    let mut below: Vec<Entity> = world.resource::<Ids>().whole(cell).into_iter().collect();
    let mut ids = Vec::new();
    while let Some(entity) = below.pop() {
        ids.extend(world.get::<SceneId>(entity).map(|id| id.0));
        let bones = world.get::<Bones>(entity).into_iter();
        ids.extend(
            bones
                .flat_map(|bones| bones.all_folded(entity))
                .map(|(id, ..)| id),
        );
        below.extend(world.get::<Children>(entity).into_iter().flatten());
    }
    ids
}

/// Notes how a cell is now.
fn note(world: &World, known: &mut Known, was: &Option<Arc<Records>>) -> Option<Arc<Records>> {
    let ids = ids_in(world, known.id);
    let is_edited = world.resource::<Game>().mode() == Mode::Edit;
    let touched = &world.resource::<Streamed>().touched;
    // Also one that is not in it any more, or was put back.
    let ever = known.ids.iter().chain(&ids);
    if is_edited && was.is_some() && !ever.into_iter().any(|id| touched.contains(id)) {
        return was.clone();
    }
    let now = edit::read_some(world, ids);
    if was.as_deref() == Some(&now) {
        return was.clone();
    }
    known.ids = now.keys().copied().collect();
    let now = Arc::new(now);
    known.source = Source::Memory(now.clone());
    Some(now)
}

fn put_away(world: &mut World, spot: Spot) {
    if world.resource::<Game>().mode() == Mode::Playing {
        mode::finish_easing(world);
    }
    send_on(world, spot);
    let mut streamed = world.resource_mut::<Streamed>();
    let Some(State::Here(was)) = streamed.states.remove(&spot) else {
        return;
    };
    let mut known = streamed.store.cells[&spot].clone();
    note(world, &mut known, &was);
    let cell = (world.resource::<Ids>().whole(known.id)).expect("it is here");
    (world.resource_mut::<Streamed>().store.cells).insert(spot, known);
    world.entity_mut(cell).despawn();
    world.resource_mut::<History>().revision += 1;
}

/// Gives what has left a cell to the one that it is in now.
fn send_on(world: &mut World, (cells, key): Spot) {
    let ids = world.resource::<Ids>();
    let Some(size) = (ids.whole(cells)).and_then(|cells| Some(world.get::<Cells>(cells)?.size))
    else {
        return;
    };
    let cell = world.resource::<Streamed>().store.cells[&(cells, key)].id;
    let below = ids.whole(cell).and_then(|cell| world.get::<Children>(cell));
    let gone: Vec<(Entity, [i32; 2], Vec3)> = (below.into_iter().flatten())
        .filter(|child| world.get::<SceneId>(**child).is_some())
        .filter_map(|child| {
            let place = world.get::<Transform>(*child)?.translation;
            let (to, place) = Cell::move_on(key, place, size)?;
            Some((*child, to, place))
        })
        .collect();
    for (entity, to, place) in gone {
        let spot = (cells, to);
        if (world.resource::<Streamed>().store.cells).contains_key(&spot) {
            fetch(world, spot);
        } else {
            let id = Id(world.resource::<Ids>().next);
            let mut record = Cell::record(cells, to, size);
            let registry = world.resource::<AppTypeRegistry>().clone();
            edit::complete(&mut record.components, world.resource(), &registry.read());
            let kinds = world.resource::<Authored>();
            for (name, value) in &mut record.components {
                let kind = kinds.find(name).expect("authored");
                *value = kind
                    .normalise(&registry.read(), value)
                    .expect("a cell is right");
            }
            edit::apply(world, &[(id, Some(Saved::Own(record)))].into());
            adopt(world);
        }
        let known = world.resource::<Streamed>().store.cells.get(&spot);
        let parent = known.and_then(|known| world.resource::<Ids>().whole(known.id));
        // Where that one is broken it stays with the old.
        let Some(parent) = parent else { continue };
        world.entity_mut(entity).insert(ChildOf(parent));
        if let Some(mut transform) = world.get_mut::<Transform>(entity) {
            transform.translation = place;
        }
        let mut easing = world.query::<(&mut TranslationEasingState, &mut RotationEasingState)>();
        if let Ok((mut translation, mut rotation)) = easing.get_mut(world, entity) {
            *translation = default();
            *rotation = default();
        }
    }
}

/// Fetches the cell of an entity that is away. Whether there was one.
pub fn bring(world: &mut World, id: Id) -> bool {
    let Some(spot) = away(world, id) else {
        return false;
    };
    fetch(world, spot);
    world.resource::<Ids>().get(id).is_some()
}

/// The cell of an entity that is in one that is not there.
pub fn away(world: &World, id: Id) -> Option<Spot> {
    if world.resource::<Ids>().get(id).is_some() {
        return None;
    }
    let Streamed { store, states, .. } = world.resource();
    // What is known of a cell that is there is from when it was read: this may have left it since.
    store.spot_among(id, |spot| {
        !matches!(states.get(spot), Some(State::Here(_) | State::Broken))
    })
}

/// The id of a cell that is away, if there is one at that place.
pub fn away_at(world: &World, cells: Id, key: [i32; 2]) -> Option<Id> {
    let Streamed { store, states, .. } = world.resource();
    let known = store.cells.get(&(cells, key))?;
    (!matches!(states.get(&(cells, key)), Some(State::Here(_)))).then_some(known.id)
}

/// Whether a `Cells` has any.
pub fn has_cells(world: &World, cells: Id) -> bool {
    let store = &world.resource::<Streamed>().store;
    store.of_cells(cells).next().is_some()
}

/// An entity that is away, as it was put there.
pub fn look_up(world: &World, id: Id) -> Option<Record> {
    let store = &world.resource::<Streamed>().store;
    let read = Reader::new(world, store, away(world, id)?).read().ok()?;
    match read.records.get(&id)? {
        Some(Saved::Own(record)) => Some(record.clone()),
        _ => None,
    }
}

/// All cells as they are now.
pub fn store(world: &mut World) -> Store {
    adopt(world);
    go_on(world, Wait::All);
    let Streamed { store, states, .. } = world.resource();
    let mut store = store.clone();
    for (spot, state) in states {
        if let State::Here(was) = state {
            let known = store.cells.get_mut(spot).expect("adopted");
            note(world, known, was);
        }
    }
    store
}

/// Puts a scene with these cells in place of the one that is there.
pub fn show(world: &mut World, records: &Records, store: Store) {
    let selected = world.resource::<Selection>().0.clone();
    // So that every game begins the same.
    origin::shift(world, Vec3::ZERO);
    *world.resource_mut::<Streamed>() = Streamed { store, ..default() };
    far::forget_others(world);
    edit::replace_all(world, records);
    let first = lookers(world)[0];
    origin::follow(world, first);
    stream(world, Wait::All);
    let ids = world.resource::<Ids>();
    let there = selected.into_iter().filter(|id| ids.get(*id).is_some());
    let there = there.collect();
    world.resource_mut::<Selection>().0 = there;
}

/// All that is in the cells that a game changed: as it is `now`, and as it was `before`.
pub fn unfold(world: &World, now: &Store, before: &Store) -> Result<[Records; 2], String> {
    let mut all = [Records::new(), Records::new()];
    let spots: BTreeSet<&Spot> = now.cells.keys().chain(before.cells.keys()).collect();
    for spot in spots {
        let [new, old] = [now, before].map(|store| store.cells.get(spot));
        let is_same = match (new, old) {
            (Some(new), Some(old)) => match (&new.source, &old.source) {
                (Source::File, Source::File) => true,
                (Source::Memory(new), Source::Memory(old)) => Arc::ptr_eq(new, old),
                _ => false,
            },
            _ => false,
        };
        if is_same {
            continue;
        }
        for (all, store) in all.iter_mut().zip([now, before]) {
            if store.cells.contains_key(spot) {
                let records = Reader::new(world, store, *spot).records();
                let records =
                    records.map_err(|error| format!("{}: {error}", store.path(*spot).display()))?;
                all.extend(records.iter().map(|(id, saved)| (*id, saved.clone())));
            }
        }
    }
    Ok(all)
}

/// A scene and its cells after `change` was made to them all as one, of which it changes only those that are `named`. What
/// then stands below something that is not there is left out.
pub fn fold(
    world: &World,
    store: &Store,
    scene: Records,
    named: &[Id],
    change: impl FnOnce(&mut Records),
) -> Result<(Records, Store), String> {
    let spots: BTreeSet<Spot> = named.iter().filter_map(|id| store.spot_of(*id)).collect();
    let mut all = scene;
    for spot in &spots {
        let records = Reader::new(world, store, *spot).records()?;
        all.extend(records.iter().map(|(id, saved)| (*id, saved.clone())));
    }
    change(&mut all);

    enum Place {
        Scene,
        In(Spot),
    }
    let place = |id: Id| {
        let mut id = id;
        loop {
            let above = match all.get(&id)?.as_ref()? {
                Saved::Changed { instance, .. } => *instance,
                Saved::Own(Record { parent: None, .. }) => return Some(Place::Scene),
                Saved::Own(Record {
                    parent: Some(parent),
                    components,
                }) => {
                    if let Some(cell) = components.get("Cell") {
                        all.get(parent)?;
                        let key = ["x", "z"].map(|along| cell[along].as_i64());
                        return Some(Place::In((*parent, [key[0]? as i32, key[1]? as i32])));
                    }
                    *parent
                }
            };
            id = above;
        }
    };
    let mut scene = Records::new();
    let mut cells: BTreeMap<Spot, Records> = BTreeMap::new();
    for (id, saved) in &all {
        let records = match place(*id) {
            Some(Place::Scene) => &mut scene,
            Some(Place::In(spot)) => cells.entry(spot).or_default(),
            None => continue,
        };
        records.insert(*id, saved.clone());
    }
    let mut store = store.clone();
    for spot in spots {
        store.cells.remove(&spot);
    }
    for (spot, records) in cells {
        let is_cell = |saved: &Option<Saved>| matches!(saved, Some(Saved::Own(record)) if record.components.contains_key("Cell"));
        let cell = records.iter().find(|(_, saved)| is_cell(saved));
        let known = Known {
            id: *cell.expect("its place is by it").0,
            ids: records.keys().copied().collect(),
            source: Source::Memory(Arc::new(records)),
        };
        store.cells.insert(spot, known);
    }
    Ok((scene, store))
}

/// After what `store` gave was saved: its files hold what is there.
pub fn mark_saved(world: &mut World, before: &Store, saved: Store) {
    let streamed = &mut *world.resource_mut::<Streamed>();
    for (spot, state) in &mut streamed.states {
        if let State::Here(was) = state
            && let Some(known) = before.cells.get(spot)
            && let Source::Memory(records) = &known.source
        {
            *was = Some(records.clone());
        }
    }
    streamed.store = saved;
    streamed.touched.clear();
    world.resource_mut::<far::Distance>().mark_saved(before);
}

/// While editing, has the cells there that a command looks at. Whether they are.
pub fn settle(world: &mut World, command: &Command) -> bool {
    if world.resource::<Game>().mode() != Mode::Edit {
        return true;
    }
    let from = match command {
        Command::Look { from, camera } | Command::Screenshot { from, camera, .. } => {
            let camera = camera.and_then(|camera| world.resource::<Ids>().whole(camera));
            let camera = camera.map(|camera| origin::true_place(world, camera).translation);
            from.map(|from| from.eye)
                .or(camera.map(|at| at.as_vec3().to_array()))
        }
        Command::Cast { from, .. } => Some(*from),
        _ => None,
    };
    if let Some(from) = from {
        world.resource_mut::<Streamed>().seen_from = Some(from.into());
        let first = lookers(world)[0];
        origin::follow(world, first);
    }
    stream(world, Wait::Nothing)
}

/// Whether some are still being read that should be there.
pub fn are_coming(world: &World) -> bool {
    let states = &world.resource::<Streamed>().states;
    states
        .values()
        .any(|state| matches!(state, State::Coming(_)))
}

/// The answer to the `Cells` command.
pub fn list(world: &mut World) -> Vec<locus_protocol::Cell> {
    let is_edited = world.resource::<Game>().mode() == Mode::Edit;
    let store = store(world);
    let states = &world.resource::<Streamed>().states;
    (store.cells.iter())
        .map(|(spot, known)| {
            let (cells, [x, z]) = *spot;
            locus_protocol::Cell {
                cells,
                x,
                z,
                id: known.id,
                entities: known.ids.len() as u32 - 1,
                here: matches!(states.get(spot), Some(State::Here(_))),
                unsaved: is_edited && matches!(known.source, Source::Memory(_)),
            }
        })
        .collect()
}
