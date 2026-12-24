//! Models: an entity with a `Model` stands for a glTF file, whose nodes appear below it as entities, as those of an
//! `Instance` do (`instance`). What the nodes are is read here, at once and from the file alone, so it never depends on
//! what is loaded when. Bevy's loader then brings what they look like, and that hangs on them as parts without an id.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use bevy::asset::{
    AssetPath, AssetTrackingSystems, LoadContext, UntypedAssetId, UntypedAssetLoadFailedEvent,
};
use bevy::ecs::entity::EntityHashMap;
use bevy::ecs::world::DeferredWorld;
use bevy::gltf::extensions::{
    ErasedGltfExtensionHandler, GltfExtensionHandler, GltfExtensionHandlers,
};
use bevy::gltf::{Gltf, GltfExtras, GltfLoaderSettings, gltf};
use bevy::math::Affine3A;
use bevy::mesh::PrimitiveTopology;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::prelude::*;
use bevy::world_serialization::WorldAsset;
use locus_protocol::{Components, Id};
use serde_json::{Value, json};

use crate::animation::{self, Clip};
use crate::bones::{self, Bones, Found, Skeleton, Skin};
use crate::edit::{Record, Records, Saved, complete};
use crate::ids::{Ids, SceneId};
use crate::instance::{self, Inner, Source, Templates};
use crate::levels::{self, Far, Levels, Said};
use crate::script::{Project, inside};
use crate::{cooked, execute, material, shape};

/// A glTF file shown below this entity, by its path in the project's `assets` directory, such as "models/tree.glb". Its
/// first scene, unless the path names another: "models/tree.glb#Scene1".
#[derive(Component, Reflect, Clone, Debug, Default)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform, Visibility)]
pub struct Model(pub String);

/// Where models are, in the project.
pub const ASSETS: &str = "assets/";
/// The object in a node's extras that holds the engine's components, as the Blender add-on writes it.
const COMPONENTS: &str = "locus";
/// What a node says by itself.
const OF_THE_NODE: [&str; 2] = ["Name", "Transform"];

/// The model's look is still being loaded. It is asked of `settle` only.
#[derive(Component)]
struct Loading;

#[derive(Component)]
struct Look(Handle<Gltf>);

/// Something a node looks like: a mesh with one material, or a light.
#[derive(Component)]
pub struct Part;

/// How far a file is that is to be loaded again. Bevy does not order the loads of one file, and of two at a time the older
/// could end last and stay for good: there is only ever one.
#[derive(Clone, Copy)]
enum Again {
    /// Once no load of it is under way.
    Wanted,
    UnderWay,
    /// It is being loaded, and has changed since.
    Outdated,
}

impl Again {
    fn wanted(self) -> Self {
        match self {
            Self::Wanted => Self::Wanted,
            Self::UnderWay | Self::Outdated => Self::Outdated,
        }
    }

    /// When a load of the file has ended.
    fn ended(self) -> Option<Self> {
        match self {
            Self::Wanted | Self::Outdated => Some(Self::Wanted),
            Self::UnderWay => None,
        }
    }
}

/// What a file is loaded again for.
#[derive(Clone, Copy, PartialEq)]
enum Coming {
    /// A newer version of it. What depends on how it looks waits for that.
    Version,
    /// The same as the cooker leaves it. It takes the place of what is shown, and nothing else changes: neither a node nor
    /// a body can tell.
    Cooked,
}

#[derive(Resource, Default)]
pub struct Looks {
    /// Models and the pictures beside them.
    coming: HashMap<AssetPath<'static>, (Again, Coming)>,
    /// Grows whenever a model gets its look: Bevy has yet to work out where its parts are.
    pub given: u64,
}

/// The file of a path and the scene it names.
pub fn split(path: &str) -> Option<(&str, usize)> {
    match path.split_once('#') {
        None => Some((path, 0)),
        Some((file, label)) => Some((file, label.strip_prefix("Scene")?.parse().ok()?)),
    }
}

pub fn check_model(Model(path): &mut Model) -> Result<(), String> {
    let fits = split(path).is_some_and(|(file, _)| inside(Path::new(file)) && is_gltf(file));
    // None yet: someone is about to choose it.
    if path.is_empty() || fits {
        return Ok(());
    }
    Err("a model is a file's path inside the project's assets directory, such as \"models/tree.glb\" or \"models/tree.glb#Scene1\"".into())
}

/// What `instance` calls the file of a `Model`.
pub fn name_of(path: &str) -> String {
    format!("{ASSETS}{path}")
}

/// Whether this is the name of a model's file.
pub fn is_gltf(file: &str) -> bool {
    file.ends_with(".glb") || file.ends_with(".gltf")
}

/// Whether `instance` calls a model by this name, and not a scene.
pub fn is_model(name: &str) -> bool {
    !name.ends_with(".bsn")
}

/// What is read of a file without loading it.
pub struct Read {
    pub records: Records,
    pub clips: Vec<Arc<Clip>>,
    pub skeleton: Option<Arc<Skeleton>>,
    /// What it calls its materials.
    pub materials: Vec<String>,
    /// The files it needs beside it, by their paths in the project.
    pub beside: Vec<String>,
    pub look: Handle<Gltf>,
}

pub fn read(name: &str, source: Source) -> Result<Read, String> {
    let (file, scene) = split(name).ok_or("no scene of a model")?;
    let path = source.project.join(file);
    let bytes = fs::read(&path).map_err(|error| error.to_string())?;
    let gltf = gltf::Gltf::from_slice(&bytes).map_err(|error| error.to_string())?;
    let there = gltf.blob.as_ref().map_or(0, Vec::len);
    let mut own =
        (gltf.buffers()).filter(|buffer| matches!(buffer.source(), gltf::buffer::Source::Bin));
    if own.any(|buffer| there < buffer.length()) {
        return Err("the file ends too early".into());
    }
    let count = gltf.scenes().count();
    let scene = (gltf.scenes().nth(scene))
        .ok_or_else(|| format!("it has no Scene{scene}; the number of its scenes is {count}"))?;
    let kind = |name: &str| source.kinds.find(name).expect("authored");
    let mut records = Records::new();
    let mut add = |id, parent, mut components: Components| {
        complete(&mut components, source.kinds, source.registry);
        // Without it nothing below would be seen.
        (components.entry("Visibility".into()))
            .or_insert_with(|| kind("Visibility").default_json(source.registry));
        records.insert(id, Some(Saved::Own(Record { parent, components })));
    };
    // glTF looks along +Z and the engine along -Z. The turn is where Bevy's GltfConvertCoordinates::rotate_scene_entity has
    // it, on one entity above all nodes, because animations set the places of the nodes themselves.
    let root = Components::from([
        ("Name".into(), json!(scene.name().unwrap_or("Scene"))),
        (
            "Transform".into(),
            normal(source, "Transform", &json!({"rotation": [0, 1, 0, 0]}))?,
        ),
    ]);
    add(ROOT, None, root);
    let nodes = nodes(&scene)?;
    let keys: HashMap<usize, Id> = (nodes.iter())
        .map(|node| (node.node.index(), node.key))
        .collect();
    let skeleton = Skeleton::read(
        &gltf,
        (nodes.iter()).map(|node| (node.node.index(), node.key, node.parent)),
    );
    for Node { node, key, parent } in nodes {
        let (translation, rotation, scale) = node.transform().decomposed();
        let place = json!({"translation": translation, "rotation": rotation, "scale": scale});
        let mut components = Components::from([
            ("Name".into(), json!(name_of_node(&node))),
            ("Transform".into(), normal(source, "Transform", &place)?),
        ]);
        for (component, value) in given(&node) {
            let value = match OF_THE_NODE.contains(&component.as_str()) {
                true => Err("the node itself says that".into()),
                false => normal(source, &component, &value),
            };
            match value {
                Ok(value) => {
                    let component = kind(&component).name.into();
                    components.insert(component, value);
                }
                Err(error) => error!(
                    "{file}: the {component} of the node {:?} is left out: {error}",
                    name_of_node(&node)
                ),
            }
        }
        add(key, Some(parent), components);
    }
    let key = |node| keys.get(&node).copied();
    Ok(Read {
        records,
        clips: animation::read(source.project, file, &bytes, &gltf, key)?,
        skeleton,
        materials: (gltf.materials().filter_map(|material| material.name()))
            .map(str::to_owned)
            .collect(),
        beside: locus_cook::beside(file, &bytes)?,
        look: load(source.assets, source.project, file),
    })
}

fn normal(source: Source, component: &str, value: &Value) -> Result<Value, String> {
    let kind = source.kinds.find(component);
    kind.and_then(|kind| kind.normalise(source.registry, value))
        .map_err(|error| error.to_string())
}

/// The engine's components that a node's extras hold.
fn given(node: &gltf::Node) -> serde_json::Map<String, Value> {
    let extras = node.extras().as_ref();
    let extras: Option<Value> = extras.and_then(|raw| serde_json::from_str(raw.get()).ok());
    match extras.and_then(|mut extras| Some(extras.get_mut(COMPONENTS)?.take())) {
        None => serde_json::Map::new(),
        Some(Value::Object(components)) => components,
        Some(other) => {
            error!(
                "the components of the node {:?} are left out: {other} is no object",
                name_of_node(node)
            );
            serde_json::Map::new()
        }
    }
}

struct Node<'a> {
    node: gltf::Node<'a>,
    /// Its id in the file, worked out from its name.
    key: Id,
    parent: Id,
}

/// The id in the file of what stands above its nodes.
pub const ROOT: Id = key("");

/// FNV-1a. Scene files hold what follows from it: this function must never change.
pub const fn key(name: &str) -> Id {
    let bytes = name.as_bytes();
    let (mut hash, mut index) = (0xcbf2_9ce4_8422_2325_u64, 0);
    while index < bytes.len() {
        hash = (hash ^ bytes[index] as u64).wrapping_mul(0x0100_0000_01b3);
        index += 1;
    }
    Id(hash)
}

fn name_of_node(node: &gltf::Node) -> String {
    let name = node.name().filter(|name| !name.is_empty());
    name.map_or_else(|| format!("Node{}", node.index()), str::to_owned)
}

/// The nodes of a scene, each after its parent. Names tell them apart, as in Blender; where another program gave one name
/// to several, so does their order.
fn nodes<'a>(scene: &gltf::Scene<'a>) -> Result<Vec<Node<'a>>, String> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut names: HashMap<String, u32> = HashMap::new();
    let mut next: Vec<_> = scene.nodes().map(|node| (node, ROOT)).collect();
    next.reverse();
    while let Some((node, parent)) = next.pop() {
        let name = name_of_node(&node);
        if !seen.insert(node.index()) {
            return Err(format!("the node {name:?} is in two places"));
        }
        let count = names.entry(name.clone()).or_default();
        *count += 1;
        let key = match count {
            1 => key(&name),
            _ => key(&format!("{name}\0{count}")),
        };
        let children = next.len();
        next.extend(node.children().map(|child| (child, key)));
        next[children..].reverse();
        found.push(Node { node, key, parent });
    }
    Ok(found)
}

pub fn plugin(app: &mut App) {
    app.world()
        .resource::<GltfExtensionHandlers>()
        .0
        .write_blocking()
        .push(Box::new(Keys));
    app.init_resource::<Looks>()
        .add_observer(show)
        .add_observer(|hung: On<Insert<ChildOf>>, mut world: DeferredWorld| {
            forget(&mut world, hung.entity);
        })
        .add_observer(|taken: On<Discard<ChildOf>>, mut world: DeferredWorld| {
            forget(&mut world, taken.entity);
        })
        .add_observer(|node: On<Insert<Inner>>, mut world: DeferredWorld| {
            forget(&mut world, node.entity);
        })
        .add_observer(|part: On<Insert<Part>>, mut world: DeferredWorld| {
            forget(&mut world, part.entity);
        })
        .add_observer(|model: On<Remove<Model>>, mut commands: Commands| {
            commands
                .entity(model.entity)
                .try_remove::<(Look, Loading, Bones)>();
        })
        .add_systems(
            PreUpdate,
            (
                cooked::serve.run_if(resource_exists::<cooked::Done>),
                instance::refresh,
                |world: &mut World| {
                    settle(world);
                },
            )
                .chain()
                .after(AssetTrackingSystems)
                .before(execute::work),
        )
        // What was loaded in this frame has been told by then, and what is begun here is there in the next one at the
        // earliest: so no news can be of an older load.
        .add_systems(Last, load_again.pipe(dress_again));
}

fn load(assets: &AssetServer, project: &Path, file: &str) -> Handle<Gltf> {
    // The game has cameras of its own, and plays the animations itself.
    (assets.load_builder())
        .with_settings(|settings: &mut GltfLoaderSettings| {
            settings.load_cameras = false;
            settings.load_animations = false;
        })
        // The project may be another directory than the one Bevy takes assets from.
        .load(AssetPath::from_path_buf(project.join(file)))
}

fn show(
    model: On<Insert<Model>>,
    models: Query<&Model>,
    assets: Res<AssetServer>,
    project: Res<Project>,
    mut commands: Commands,
) {
    let Ok(Model(path)) = models.get(model.entity) else {
        return;
    };
    let mut entity = commands.entity(model.entity);
    match split(path).filter(|(file, _)| !file.is_empty()) {
        Some((file, _)) => {
            entity.try_insert((Look(load(&assets, &project.0, &name_of(file))), Loading))
        }
        None => entity.try_remove::<(Look, Loading)>(),
    };
}

/// Loads the newest version of a file. Until it is there, its models have the old look.
pub fn reload(world: &mut World, name: &str) {
    let (file, _) = split(name).expect("it has been read");
    let assets = world.resource::<AssetServer>().clone();
    let project = &world.resource::<Project>().0;
    let look = load(&assets, project, file);
    // Pictures beside it, if any is shown, are read again only when asked for by themselves.
    let files = world.resource::<Templates>().files(name);
    let paths: Vec<AssetPath> = files
        .map(|file| split(file).map_or(file.as_str(), |(file, _)| file))
        .map(|file| AssetPath::from_path_buf(project.join(file)))
        .collect();
    let coming = &mut world.resource_mut::<Looks>().coming;
    for path in paths {
        let before = coming.get(&path);
        let again = before.map_or(Again::Wanted, |(again, _)| again.wanted());
        coming.insert(path, (again, Coming::Version));
    }
    let mut models = world.query::<(&SceneId, Entity, &Look)>();
    let using: Vec<(Id, Entity)> = (models.iter(world))
        .filter(|(.., Look(used))| *used == look)
        .map(|(id, entity, _)| (id.0, entity))
        .collect();
    for (id, entity) in using {
        world.entity_mut(entity).insert(Loading);
        dress(world, id, entity, &look);
    }
}

/// Shows a file as it is now cooked. `false` if that has to wait until the file itself is there.
pub fn swap(world: &mut World, file: &str) -> bool {
    let path = AssetPath::from_path_buf(world.resource::<Project>().0.join(file));
    let assets = world.resource::<AssetServer>().clone();
    let Some(look) = assets.get_handle::<Gltf>(&path) else {
        // No longer in use.
        return true;
    };
    let coming = &mut world.resource_mut::<Looks>().coming;
    if coming.contains_key(&path) {
        return false;
    }
    if !assets.is_loaded_with_dependencies(&look) {
        return assets.load_state(&look).is_failed();
    }
    coming.insert(path, (Again::Wanted, Coming::Cooked));
    true
}

/// Whether a cooked file is about to take the place of its source.
pub fn is_swapping(world: &World) -> bool {
    let mut coming = world.resource::<Looks>().coming.values();
    coming.any(|(_, what)| *what == Coming::Cooked)
}

/// Begins the loads that are wanted, each when the one before it has ended. The files that are there as they were cooked.
fn load_again(
    mut models: MessageReader<AssetEvent<Gltf>>,
    mut pictures: MessageReader<AssetEvent<Image>>,
    mut failed: MessageReader<UntypedAssetLoadFailedEvent>,
    assets: Res<AssetServer>,
    mut looks: ResMut<Looks>,
) -> Vec<AssetPath<'static>> {
    /// The asset that a load has just put in its place.
    fn there<A: Asset>(event: &AssetEvent<A>) -> Option<UntypedAssetId> {
        match event {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => Some(id.untyped()),
            _ => None,
        }
    }
    let ended = (models.read().filter_map(there))
        .chain(pictures.read().filter_map(there))
        .chain(failed.read().map(|event| event.id));
    let coming = &mut looks.coming;
    let mut cooked = Vec::new();
    for id in ended {
        let path = assets.get_path(id).map(AssetPath::into_owned);
        if let Some(path) = path
            && let Some((again, what)) = coming.get_mut(&path)
        {
            match again.ended() {
                Some(next) => *again = next,
                None => {
                    if *what == Coming::Cooked {
                        cooked.push(path.clone());
                    }
                    coming.remove(&path);
                }
            }
        }
    }
    // No longer in use, or never shown, as the pictures of a cooked model.
    coming.retain(|path, _| assets.get_path_id(path).is_some());
    let is_model = |path: &AssetPath| assets.get_handle::<Gltf>(path).is_some();
    // A model loads those pictures itself whose last load has failed, so it comes after them.
    let pictures = coming.keys().any(|path| !is_model(path));
    for (path, (again, _)) in coming.iter_mut() {
        let mut ids = assets.get_path_ids(path).into_iter();
        if matches!(again, Again::Wanted)
            && !(pictures && is_model(path))
            && !ids.any(|id| assets.load_state(id).is_loading())
        {
            assets.reload(path);
            *again = Again::UnderWay;
        }
    }
    cooked
}

/// A cooked mesh has a skin of only its own bones, and there may be one more for all of them: the parts are made anew,
/// and seen from the next frame on.
fn dress_again(In(files): In<Vec<AssetPath<'static>>>, world: &mut World) {
    let mut models = world.query::<(&SceneId, Entity, &Look)>();
    let is_cooked = |look: &Look| look.0.path().is_some_and(|path| files.contains(path));
    let using: Vec<(Id, Entity, Handle<Gltf>)> = (models.iter(world))
        .filter(|(.., look)| is_cooked(look))
        .map(|(id, entity, look)| (id.0, entity, look.0.clone()))
        .collect();
    for (id, entity, look) in using {
        dress(world, id, entity, &look);
        world.resource_mut::<Looks>().given += 1;
    }
}

/// Dresses the models whose files are there. Whether none is left; what depends on how models look waits for that. All are
/// dressed at once and in the order of their ids, so that no run depends on which file came first.
pub fn settle(world: &mut World) -> bool {
    let mut models = world.query_filtered::<(&SceneId, Entity, &Look), With<Loading>>();
    let mut loading: Vec<(Id, Entity, Handle<Gltf>)> = (models.iter(world))
        .map(|(id, entity, look)| (id.0, entity, look.0.clone()))
        .collect();
    let (assets, looks) = (world.resource::<AssetServer>(), world.resource::<Looks>());
    let is_there = |look: &Handle<Gltf>| {
        // One that can't be loaded has been reported in the log; nothing is to wait for it.
        let done = assets.is_loaded_with_dependencies(look)
            || assets.load_state(look).is_failed()
            || assets.recursive_dependency_load_state(look).is_failed();
        let coming = look.path().and_then(|path| looks.coming.get(path));
        done && !coming.is_some_and(|(_, what)| *what == Coming::Version)
    };
    if !loading.iter().all(|(.., look)| is_there(look)) {
        return false;
    }
    loading.sort_unstable_by_key(|(id, ..)| *id);
    for (id, entity, look) in loading {
        dress(world, id, entity, &look);
        world.entity_mut(entity).remove::<Loading>();
        shape::harden_below(world, entity);
        world.resource_mut::<Looks>().given += 1;
    }
    true
}

/// What `nodes_of` found for a model, until something is hung elsewhere below it.
#[derive(Component)]
struct Nodes(Option<Arc<BTreeMap<Id, Found>>>);

/// Something is hung below another, or no longer is: whoever is above has to look again.
fn forget(world: &mut DeferredWorld, entity: Entity) {
    let above = |entity: &Entity| world.get::<ChildOf>(*entity).map(ChildOf::parent);
    let line: Vec<Entity> = std::iter::successors(Some(entity), above).collect();
    for entity in line {
        if let Some(mut nodes) = world.get_mut::<Nodes>(entity) {
            nodes.0 = None;
        }
    }
}

/// The nodes of a model as `nodes_of` has them, looked up once.
pub fn live_nodes(world: &mut World, model: Id, entity: Entity) -> Arc<BTreeMap<Id, Found>> {
    let known = world.get::<Nodes>(entity).and_then(|nodes| nodes.0.clone());
    known.unwrap_or_else(|| {
        let nodes = Arc::new(nodes_of(world, model, entity));
        world.entity_mut(entity).insert(Nodes(Some(nodes.clone())));
        nodes
    })
}

/// What a model's nodes are, by their ids in its file. Those that the game put elsewhere are not among them.
pub fn nodes_of(world: &World, model: Id, entity: Entity) -> BTreeMap<Id, Found> {
    let bones = world.get::<Bones>(entity).into_iter();
    let folded = bones.flat_map(|bones| bones.all_folded(entity));
    let mut nodes: BTreeMap<Id, Found> = folded.map(|(_, key, bone)| (key, bone)).collect();
    let mut below = vec![entity];
    while let Some(entity) = below.pop() {
        for child in world.get::<Children>(entity).into_iter().flatten() {
            if world.get::<Part>(*child).is_some() {
                continue;
            }
            below.push(*child);
            if let Some(node) = world.get::<Inner>(*child).and_then(|inner| inner.node)
                && node.model == Some(model)
            {
                nodes.insert(node.key, Found::There(*child));
            }
        }
    }
    nodes
}

/// Hangs what the loader made on the nodes of a model, in place of what hung there.
fn dress(world: &mut World, model: Id, entity: Entity, look: &Handle<Gltf>) {
    let Some(Model(path)) = world.get(entity) else {
        return;
    };
    let scene = split(path).map_or(0, |(_, scene)| scene);
    let Some(scene) = (world.resource::<Assets<Gltf>>().get(look))
        .and_then(|gltf| gltf.scenes.get(scene).cloned())
    else {
        return;
    };
    let file = name_of(path);
    bones::open(world, entity);
    let nodes: BTreeMap<Id, Entity> = (nodes_of(world, model, entity).into_iter())
        .filter_map(|(key, node)| Some((key, node.whole()?)))
        .collect();
    let skeleton = world.resource::<Templates>().skeleton(&file);
    if let Some(skeleton) = &skeleton {
        let bones = Bones::new(skeleton.clone(), |key| nodes.get(&key).copied());
        world.entity_mut(entity).insert(bones);
    }
    let old: Vec<Entity> = (nodes.values())
        .flat_map(|node| world.get::<Children>(*node).into_iter().flatten())
        .copied()
        .filter(|child| world.get::<Part>(*child).is_some())
        .collect();
    for part in old {
        world.despawn(part);
    }
    let registry = world.resource::<AppTypeRegistry>().clone();
    world.resource_scope(|world, scenes: Mut<Assets<WorldAsset>>| {
        let Some(WorldAsset { world: made }) = scenes.get(&scene) else {
            return;
        };
        let (Some(mut keys), Some(mut parts)) = (
            made.try_query::<(Entity, &Key)>(),
            made.try_query::<(Entity, &PartOf)>(),
        ) else {
            return;
        };
        let mut map = EntityHashMap::default();
        // Nodes that the game took away, or that only the other of two versions has.
        let mut strays = Vec::new();
        for (node, Key(key)) in keys.iter(made) {
            let live = nodes.get(key).copied().unwrap_or_else(|| {
                let stray = world.spawn_empty().id();
                strays.push(stray);
                stray
            });
            map.insert(node, live);
        }
        let scene = scenes.get(&scene).expect("there above");
        if let Err(error) = scene.write_to_world_with(world, &mut map, &registry) {
            error!("the model of entity {} can't be shown: {error}", model.0);
        }
        for (part, PartOf(node)) in parts.iter(made) {
            let (Some(live), Some(node)) = (map.get(&part), map.get(node)) else {
                continue;
            };
            let mut live = world.entity_mut(*live);
            if let (Some(skin), Some(skeleton)) = (made.get::<SkinnedMesh>(part), &skeleton) {
                let bone = |joint: &Entity| skeleton.at(made.get::<Key>(*joint)?.0);
                live.insert((
                    Skin {
                        figure: entity,
                        bones: skin.joints.iter().map(bone).collect(),
                    },
                    SkinnedMesh {
                        joints: bones::no_joints(skin.joints.len()),
                        ..skin.clone()
                    },
                ));
            }
            live.insert((Part, ChildOf(*node)));
        }
        for stray in strays {
            world.despawn(stray);
        }
    });
    world.flush();
    material::lay(world, entity);
}

/// In the loader's world: the index of a node, then its id in the file.
#[derive(Component)]
#[component(clone_behavior = Ignore)]
struct Index(usize);

#[derive(Component)]
#[component(clone_behavior = Ignore)]
struct Key(Id);

/// In the loader's world, on a part: its node.
#[derive(Component)]
#[component(clone_behavior = Ignore)]
struct PartOf(Entity);

/// In the loader's world, on a node of the cooker's own: what `Said::Far` says.
#[derive(Component)]
#[component(clone_behavior = Ignore)]
struct OfFar(f32, Vec<usize>);

/// Makes the loader's scenes such that they can be laid over the engine's own entities for the nodes.
struct Keys;

impl GltfExtensionHandler for Keys {
    fn dyn_clone(&self) -> Box<dyn ErasedGltfExtensionHandler> {
        Box::new(Self)
    }

    fn on_gltf_node(
        &mut self,
        _: &mut LoadContext<'_>,
        node: &gltf::Node,
        entity: &mut EntityWorldMut,
    ) {
        entity.insert(Index(node.index()));
        if let Some(Said::Far { far, stands_for }) = Said::of(node.extras()) {
            entity.insert(OfFar(far, stands_for));
        }
    }

    fn on_spawn_mesh_and_material(
        &mut self,
        context: &mut LoadContext<'_>,
        primitive: &gltf::Primitive,
        _: &gltf::Mesh,
        _: &gltf::Material,
        entity: &mut EntityWorldMut,
        _: &str,
    ) {
        let own = entity.get::<Mesh3d>().map(|mesh| mesh.0.clone());
        if let Some(levels) = own.and_then(|own| levels::read(context, primitive, own)) {
            entity.insert(levels);
        }
    }

    fn on_scene_completed(
        &mut self,
        _: &mut LoadContext<'_>,
        scene: &gltf::Scene,
        root: Entity,
        world: &mut World,
    ) {
        // Refused by `read`, which says why.
        let keys: HashMap<usize, Id> = (nodes(scene).into_iter().flatten())
            .map(|node| (node.node.index(), node.key))
            .collect();
        let found: Vec<(Entity, usize)> = (world.query::<(Entity, &Index)>().iter(world))
            .map(|(entity, index)| (entity, index.0))
            .collect();
        for (node, _) in &found {
            let children: Vec<Entity> = (world.get::<Children>(*node).into_iter().flatten())
                .copied()
                .collect();
            for child in children {
                let mut child = world.entity_mut(child);
                child.remove::<ChildOf>();
                if !child.contains::<Index>() {
                    child.insert(PartOf(*node));
                }
            }
        }
        let at: HashMap<usize, Entity> = found.iter().map(|(node, at)| (*at, *node)).collect();
        let parts: Vec<(Entity, Entity)> = (world.query::<(Entity, &PartOf)>().iter(world))
            .map(|(part, of)| (part, of.0))
            .collect();
        for (node, index) in found {
            if let Some(OfFar(error, stands_for)) = world.entity_mut(node).take() {
                // No node of the source, so nothing knows it: its mesh goes to the first of those that it stands for.
                let nodes: Vec<Entity> = (stands_for.iter())
                    .filter_map(|index| at.get(index).copied())
                    .collect();
                let of = |some: &[Entity]| -> Vec<Entity> {
                    let of = parts.iter().filter(|(_, of)| some.contains(of));
                    of.map(|(part, _)| *part).collect()
                };
                let others = of(&nodes);
                for mesh in of(&[node]) {
                    let mut mesh = world.entity_mut(mesh);
                    levels::far(&mut mesh, error, others.clone());
                    mesh.insert(PartOf(nodes[0]));
                }
                world.despawn(node);
                continue;
            }
            // The records say these, and a person or a game may have changed them.
            world
                .entity_mut(node)
                .remove::<(ChildOf, Name, Transform, GlobalTransform)>()
                .remove::<(Visibility, InheritedVisibility, ViewVisibility)>()
                // Read by the engine itself.
                .remove::<GltfExtras>()
                .insert(Key(keys[&index]));
        }
        world.despawn(root);
    }
}

/// The triangles that an entity's meshes show, as seen from it: a node's own or, for one with a `Model`, those of all its
/// nodes but the ones that are solid themselves. In an order that follows from where they are: the cooker changes that of
/// the file, and what a body does must not depend on it.
pub fn triangles(world: &World, entity: Entity) -> Vec<[Vec3; 3]> {
    let meshes = world.resource::<Assets<Mesh>>();
    let mut found = Vec::new();
    let mut below = vec![(entity, Affine3A::IDENTITY)];
    let whole = world.get::<Model>(entity).and(world.get::<SceneId>(entity));
    while let Some((entity, place)) = below.pop() {
        for child in world.get::<Children>(entity).into_iter().flatten() {
            let of_model = world
                .get::<Inner>(*child)
                .and_then(|inner| inner.node?.model);
            let in_whole = whole.is_some_and(|id| of_model == Some(id.0))
                && world.get::<shape::Solid>(*child).is_none();
            let is_part = world.get::<Part>(*child).is_some();
            if !in_whole && !is_part || world.get::<Far>(*child).is_some() {
                continue;
            }
            let local = world.get::<Transform>(*child).copied().unwrap_or_default();
            let place = place * local.compute_affine();
            below.push((*child, place));
            let mesh = first_mesh(world, *child).filter(|_| is_part);
            let corners = mesh.and_then(|mesh| meshes.get(mesh)).map(corners);
            let placed =
                |triangle: [Vec3; 3]| triangle.map(|corner| place.transform_point3(corner));
            found.extend(corners.into_iter().flatten().map(placed));
        }
    }
    let place = |a: &Vec3, b: &Vec3| {
        let axes = a.to_array().into_iter().zip(b.to_array());
        axes.fold(Ordering::Equal, |order, (a, b)| order.then(a.total_cmp(&b)))
    };
    for triangle in &mut found {
        let first = (0..3).min_by(|a, b| place(&triangle[*a], &triangle[*b]));
        triangle.rotate_left(first.expect("one of three"));
    }
    found.sort_unstable_by(|a, b| {
        let corners = a.iter().zip(b);
        corners.fold(Ordering::Equal, |order, (a, b)| {
            order.then_with(|| place(a, b))
        })
    });
    found
}

/// The mesh that a part is, whichever is drawn now.
pub fn first_mesh(world: &World, part: Entity) -> Option<&Handle<Mesh>> {
    let levels = world.get::<Levels>(part).map(Levels::first);
    levels.or_else(|| Some(&world.get::<Mesh3d>(part)?.0))
}

/// The same for parts that are not in the world.
pub fn first_mesh_of<'a>(mesh: &'a Mesh3d, levels: Option<&'a Levels>) -> &'a Handle<Mesh> {
    levels.map_or(&mesh.0, Levels::first)
}

fn corners(mesh: &Mesh) -> Vec<[Vec3; 3]> {
    if let Ok(triangles) = mesh.triangles() {
        return triangles.map(|triangle| triangle.vertices).collect();
    }
    // The loader takes the indices off a mesh without normals, to give each triangle its own.
    let positions = (mesh.primitive_topology() == PrimitiveTopology::TriangleList)
        .then(|| mesh.attribute(Mesh::ATTRIBUTE_POSITION)?.as_float3())
        .flatten();
    let (triangles, _) = positions.unwrap_or_default().as_chunks();
    triangles
        .iter()
        .map(|triangle| triangle.map(Vec3::from))
        .collect()
}

/// Whether the entity is a model that has no look yet, or a node of one.
pub fn is_loading(world: &World, entity: Entity) -> bool {
    let of = (world.get::<Inner>(entity)).and_then(|inner| inner.node?.model);
    let model = match of {
        // Nodes may be put into the world before their model.
        Some(model) => world.resource::<Ids>().whole(model),
        None => Some(entity),
    };
    model.is_none_or(|model| {
        world.get::<Loading>(model).is_some() || world.get::<Look>(model).is_none()
    })
}
