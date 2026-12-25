//! The bones of a model as one: a figure of 400 bones has one component with the places of all of them, which its skins are
//! drawn from.
//!
//! While a game runs, a bone that has nothing but a name and a place, and that nobody holds, is folded: it is no entity,
//! only a place in the `Bones` of its figure. It keeps its id, and `Ids::get` says which of the two it is, so that whoever
//! asks has to choose. What is above a bone that is an entity is one too. All that look at a bone, and what they do:
//!
//! - read it where it is: animations, skins, cloth, levels of detail and bounds; `get`, `query`, saved games and playtests; a
//!   script's `place`, `get` and `readTransforms`; a camera that follows or frames it, a walker that goes to it; the forms
//!   of a ragdoll, and what it is hit on;
//! - have it made an entity for the rest of the game (`hold`, `hold_tree`, `wake`): every edit of it, below it, or of what it
//!   hangs on; what a script or a timeline writes; choosing it, and with it the editor's view of bones; feet, chains that jiggle, the
//!   pieces of a ragdoll; a sound that it makes;
//! - never meet one, as what they look for makes it more than a name and a place: rays, physics and senses; sounds,
//!   effects, scripts and signals on a bone; all that hangs on it;
//! - have all folded anew (`open`): a model that is cooked, moved or read again while the game runs.
//!
//! Bevy takes the matrices of a skin from an entity for each bone. Of its own way only two things are used, both public:
//! where it has put a skin in its buffer (`SkinUniforms::skin_byte_offset`), and that buffer (`current_staging_buffer`), into
//! which `give` writes after Bevy did (`extract_skins`). They are to be looked at with each new version of Bevy.

use std::any::TypeId;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use avian3d::prelude::{RotationInterpolation, TranslationInterpolation};
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{VisibilitySystems, calculate_bounds};
use bevy::ecs::component::ComponentId;
use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::gltf::gltf;
use bevy::math::{Affine3A, Vec3A};
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::pbr::{SkinUniforms, extract_skins};
use bevy::prelude::*;
use bevy::reflect::TypeRegistry;
use bevy::render::{Extract, ExtractSchedule, RenderApp};
use bevy_transform_interpolation::{RotationEasingState, TranslationEasingState};
use locus_protocol::{Id, Mode};
use serde_json::{Value, json};

use crate::author::{Kind, to_json};
use crate::ids::{Ids, SceneId};
use crate::instance::Inner;
use crate::look::Selection;
use crate::mode::{self, Game};
use crate::script::Waiting;

/// What an id of the scene leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Found {
    There(Entity),
    /// The bone at this place among the `Bones` of an entity.
    Folded {
        figure: Entity,
        at: usize,
    },
}

impl From<Entity> for Found {
    fn from(entity: Entity) -> Self {
        Self::There(entity)
    }
}

impl Found {
    /// All components that commands see on a folded one.
    pub const HAS: [TypeId; 3] = [
        TypeId::of::<Name>(),
        TypeId::of::<Transform>(),
        TypeId::of::<Visibility>(),
    ];

    /// For what a folded bone can't have or be: anything but a name and a place.
    pub fn whole(self) -> Option<Entity> {
        match self {
            Self::There(entity) => Some(entity),
            Self::Folded { .. } => None,
        }
    }

    /// The entity that stands for it: itself, or the whole figure.
    pub fn stands_for(self) -> Entity {
        match self {
            Self::There(entity) => entity,
            Self::Folded { figure, .. } => figure,
        }
    }

    /// Where it is in the world as it is seen in this frame.
    pub fn seen(self, world: &World) -> Option<Affine3A> {
        Some(match self {
            Self::There(entity) => world.get::<GlobalTransform>(entity)?.affine(),
            Self::Folded { figure, at } => world.get::<Bones>(figure)?.seen[at],
        })
    }

    pub fn name(self, world: &World) -> Option<String> {
        match self {
            Self::There(entity) => world.get::<Name>(entity).map(ToString::to_string),
            Self::Folded { .. } => {
                let name = self.inner(world)?.components.get("Name")?;
                name.as_str().map(str::to_owned)
            }
        }
    }

    pub fn transform(self, world: &World) -> Option<Transform> {
        match self {
            Self::There(entity) => world.get(entity).copied(),
            Self::Folded { figure, at } => Some(world.get::<Bones>(figure)?.places.now[at]),
        }
    }

    pub fn above(self, world: &World) -> Option<Self> {
        match self {
            Self::There(entity) => Some(world.get::<ChildOf>(entity)?.parent().into()),
            Self::Folded { figure, at } => world.get::<Bones>(figure)?.above(figure, at),
        }
    }

    pub fn inner(self, world: &World) -> Option<&Inner> {
        match self {
            Self::There(entity) => world.get(entity),
            Self::Folded { figure, at } => Some(&world.get::<Bones>(figure)?.folded(at)?.inner),
        }
    }

    /// A component as commands see it.
    pub fn value(self, world: &World, kind: &Kind, registry: &TypeRegistry) -> Option<Value> {
        match self {
            Self::There(entity) => kind.capture(registry, world.entity(entity)),
            Self::Folded { .. } if kind.type_id == TypeId::of::<Transform>() => {
                Some(to_json(registry, &self.transform(world)?))
            }
            Self::Folded { .. } => self.inner(world)?.components.get(kind.name).cloned(),
        }
    }
}

/// Whether bones are folded. `LOCUS_BONES=entities` has all stay entities, to find out whether a fault is of this.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Folding {
    #[default]
    WhilePlaying,
    Never,
}

/// On a bone that is to stay an entity.
#[derive(Component)]
struct Held;

/// The bones of a model's file, those above first.
pub struct Skeleton {
    /// Their ids in the file.
    keys: Vec<Id>,
    /// The place of the one above. None: that is no bone.
    pub above: Vec<Option<usize>>,
    at: HashMap<Id, usize>,
}

impl Skeleton {
    /// Of the nodes, each with its id and that of the one above, which comes before it, those that a skin of the file names.
    /// None without a skin.
    pub fn read(
        gltf: &gltf::Gltf,
        nodes: impl Iterator<Item = (usize, Id, Id)>,
    ) -> Option<Arc<Self>> {
        let mut is_bone = vec![false; gltf.nodes().len()];
        for bone in gltf.skins().flat_map(|skin| skin.joints()) {
            is_bone[bone.index()] = true;
        }
        let mut all = Self {
            keys: Vec::new(),
            above: Vec::new(),
            at: HashMap::new(),
        };
        for (_, key, above) in nodes.filter(|(node, ..)| is_bone[*node]) {
            all.above.push(all.at(above));
            all.at.insert(key, all.keys.len());
            all.keys.push(key);
        }
        (!all.keys.is_empty()).then(|| Arc::new(all))
    }

    /// The place of a bone among them, by its id in the file.
    pub fn at(&self, key: Id) -> Option<usize> {
        self.at.get(&key).copied()
    }
}

enum Bone {
    There(Entity),
    Folded(Box<Folded>),
    /// The game took it away.
    Gone,
}

struct Folded {
    id: Id,
    inner: Inner,
    /// The entity that the topmost ones hang on.
    on: Option<Entity>,
}

/// Of all bones, as those above them see them. Only those that are folded go by it.
#[derive(Default)]
pub struct Places {
    /// At the end of the last tick, or already in this one.
    pub now: Vec<Transform>,
    /// At the end of the one before, for what is drawn between two.
    pub before: Vec<Transform>,
}

/// On an entity with a `Model` that has a skin.
#[derive(Component)]
#[component(on_discard = release)]
pub struct Bones {
    pub skeleton: Arc<Skeleton>,
    all: Vec<Bone>,
    places: Places,
    /// Where each is in the world as it is seen in this frame. One that is taken away stays where it was.
    pub seen: Vec<Affine3A>,
    /// Whether those that can be folded are still to be.
    is_open: bool,
}

impl Bones {
    pub fn new(skeleton: Arc<Skeleton>, entity: impl Fn(Id) -> Option<Entity>) -> Self {
        let bone = |key: &Id| entity(*key).map_or(Bone::Gone, Bone::There);
        let count = skeleton.keys.len();
        Self {
            all: skeleton.keys.iter().map(bone).collect(),
            places: Places {
                now: vec![Transform::IDENTITY; count],
                before: vec![Transform::IDENTITY; count],
            },
            seen: vec![Affine3A::IDENTITY; count],
            is_open: true,
            skeleton,
        }
    }

    fn folded(&self, at: usize) -> Option<&Folded> {
        match &self.all[at] {
            Bone::Folded(folded) => Some(folded),
            _ => None,
        }
    }

    pub fn found(&self, figure: Entity, at: usize) -> Option<Found> {
        match self.all.get(at)? {
            Bone::There(entity) => Some(Found::There(*entity)),
            Bone::Folded(_) => Some(Found::Folded { figure, at }),
            Bone::Gone => None,
        }
    }

    /// What a folded one hangs on.
    fn above(&self, figure: Entity, at: usize) -> Option<Found> {
        match self.skeleton.above[at] {
            Some(above) => self.found(figure, above),
            None => self.folded(at)?.on.map(Found::There),
        }
    }

    /// Those that are folded, with the ids in the scene and in the file.
    pub fn all_folded(&self, figure: Entity) -> impl Iterator<Item = (Id, Id, Found)> {
        let keys = self.skeleton.keys.iter().enumerate();
        keys.filter_map(move |(at, key)| {
            Some((self.folded(at)?.id, *key, Found::Folded { figure, at }))
        })
    }
}

fn release(mut world: DeferredWorld, context: HookContext) {
    let figure = context.entity;
    let bones = world.get::<Bones>(figure).expect("still there");
    let gone: Vec<Id> = bones.all_folded(figure).map(|(id, ..)| id).collect();
    world.resource_mut::<Ids>().unfold(&gone);
}

/// The places of an entity's bones, to be given back.
pub fn lend(world: &mut World, figure: Entity) -> Places {
    let bones = world.get_mut::<Bones>(figure);
    bones.map_or_else(default, |mut bones| std::mem::take(&mut bones.places))
}

pub fn give_back(world: &mut World, figure: Entity, places: Places) {
    if let Some(mut bones) = world.get_mut::<Bones>(figure) {
        bones.places = places;
    }
}

/// The entity with this id, to be changed or held on to.
pub fn wake(world: &mut World, id: Id) -> Option<Entity> {
    let found = world.resource::<Ids>().get(id)?;
    Some(hold(world, found))
}

/// Has a bone be an entity for the rest of the game.
pub fn hold(world: &mut World, bone: impl Into<Found>) -> Entity {
    let entity = match bone.into() {
        Found::There(entity) => entity,
        Found::Folded { figure, at } => {
            unfold(world, figure, |one| one == at);
            let bones = world.get::<Bones>(figure).expect("it has this one");
            let made = bones.found(figure, at).and_then(Found::whole);
            made.expect("just unfolded")
        }
    };
    let runs = world.resource::<Game>().mode() != Mode::Edit;
    let mut one = world.entity_mut(entity);
    let is_node = one.get::<Inner>().is_some_and(|inner| inner.node.is_some());
    if runs && is_node && !one.contains::<Held>() {
        one.insert(Held);
    }
    entity
}

/// The same with all bones below it, or below an entity that they hang on.
pub fn hold_tree(world: &mut World, top: impl Into<Found>) -> Entity {
    let top = hold(world, top);
    let above = |entity: &Entity| world.get::<ChildOf>(*entity).map(ChildOf::parent);
    let mut line = std::iter::successors(Some(top), above);
    let Some(figure) = line.find(|entity| world.get::<Bones>(*entity).is_some()) else {
        return top;
    };
    let bones = world.get::<Bones>(figure).expect("just found");
    let is_below =
        |entity: Entity| std::iter::successors(Some(entity), above).any(|above| above == top);
    let mut wanted: Vec<bool> = Vec::new();
    for (bone, over) in bones.all.iter().zip(&bones.skeleton.above) {
        wanted.push(match (bone, over) {
            (Bone::There(entity), _) if *entity == top => true,
            (_, Some(over)) => wanted[*over],
            (Bone::There(entity), None) => is_below(*entity),
            (Bone::Folded(folded), None) => folded.on.is_some_and(is_below),
            (Bone::Gone, None) => false,
        });
    }
    unfold(world, figure, |at| wanted[at]);
    let bones = world.get::<Bones>(figure).expect("just found");
    let all = (0..wanted.len()).filter(|at| wanted[*at]);
    let all: Vec<Found> = all.filter_map(|at| bones.found(figure, at)).collect();
    for bone in all {
        hold(world, bone);
    }
    top
}

/// Has the bones of an entity be entities until the next tick folds them anew.
pub fn open(world: &mut World, figure: Entity) {
    unfold(world, figure, |_| true);
    if let Some(mut bones) = world.get_mut::<Bones>(figure) {
        bones.is_open = true;
    }
}

/// The same of all there are.
pub fn open_all(world: &mut World) {
    let mut figures = world.query_filtered::<Entity, With<Bones>>();
    let figures: Vec<Entity> = figures.iter(world).collect();
    for figure in figures {
        open(world, figure);
    }
}

/// Makes entities of those that are wanted, and of all above them.
fn unfold(world: &mut World, figure: Entity, is_wanted: impl Fn(usize) -> bool) {
    let Some(mut bones) = world.get_mut::<Bones>(figure) else {
        return;
    };
    let mut wanted: Vec<bool> = (0..bones.all.len()).map(is_wanted).collect();
    for at in (0..wanted.len()).rev() {
        if let (true, Some(above)) = (wanted[at], bones.skeleton.above[at]) {
            wanted[above] = true;
        }
    }
    let mut made = Vec::new();
    for at in (0..wanted.len()).filter(|at| wanted[*at]) {
        match std::mem::replace(&mut bones.all[at], Bone::Gone) {
            Bone::Folded(folded) => made.push((at, *folded)),
            other => bones.all[at] = other,
        }
    }
    for (at, Folded { id, inner, on }) in made {
        let bones = world.get::<Bones>(figure).expect("just asked");
        let on = match bones.skeleton.above[at] {
            Some(above) => bones.found(figure, above).and_then(Found::whole),
            None => on,
        };
        let (now, before) = (bones.places.now[at], bones.places.before[at]);
        let seen = GlobalTransform::from(bones.seen[at]);
        let name = inner.components["Name"].as_str().unwrap_or_default();
        let name = Name::new(name.to_owned());
        let bone = (SceneId(id), inner, name, now, seen, Visibility::Inherited);
        let mut bone = world.spawn(bone);
        if now != before {
            bone.insert((
                (TranslationInterpolation, RotationInterpolation),
                TranslationEasingState {
                    start: Some(before.translation),
                    end: Some(now.translation),
                },
                RotationEasingState {
                    start: Some(before.rotation),
                    end: Some(now.rotation),
                },
            ));
        }
        let bone = bone.id();
        // Else the game has taken away what it hung on.
        if let Some(on) = on.filter(|on| world.get_entity(*on).is_ok()) {
            world.entity_mut(bone).insert(ChildOf(on));
        }
        let mut bones = world.get_mut::<Bones>(figure).expect("just asked");
        bones.all[at] = Bone::There(bone);
    }
}

/// What a bone may have and still be folded.
pub struct Plain(HashSet<ComponentId>);

impl FromWorld for Plain {
    fn from_world(world: &mut World) -> Self {
        Self(HashSet::from([
            world.register_component::<SceneId>(),
            world.register_component::<Inner>(),
            world.register_component::<ChildOf>(),
            world.register_component::<Children>(),
            world.register_component::<Name>(),
            world.register_component::<Transform>(),
            world.register_component::<GlobalTransform>(),
            world.register_component::<TransformTreeChanged>(),
            world.register_component::<Visibility>(),
            world.register_component::<InheritedVisibility>(),
            world.register_component::<ViewVisibility>(),
            world.register_component::<TranslationInterpolation>(),
            world.register_component::<RotationInterpolation>(),
            world.register_component::<TranslationEasingState>(),
            world.register_component::<RotationEasingState>(),
        ]))
    }
}

impl Plain {
    /// Whether a bone is as in its file but for its place, and only has children that are folded.
    fn fits(&self, world: &World, bone: Entity, folded: &HashSet<Entity>) -> bool {
        let bone = world.entity(bone);
        let (Some(SceneId(id)), Some(inner)) = (bone.get(), bone.get::<Inner>()) else {
            return false;
        };
        let parent = bone.get::<ChildOf>().map(ChildOf::parent);
        let parent = parent.and_then(|parent| world.get::<SceneId>(parent));
        let name = bone.get::<Name>().map(Name::as_str);
        let in_file = |component: &str| inner.components.get(component);
        bone.archetype()
            .components()
            .iter()
            .all(|one| self.0.contains(one))
            && inner.components.len() == 3
            && in_file("Transform").is_some()
            && in_file("Name").and_then(|name| name.as_str()) == name
            && in_file("Visibility") == Some(&json!("Inherited"))
            && bone.get() == Some(&Visibility::Inherited)
            && parent.is_some_and(|parent| parent.0 == inner.parent)
            && (bone.get::<Children>().into_iter().flatten()).all(|child| folded.contains(child))
            && !world.resource::<Selection>().0.contains(id)
    }
}

/// At the beginning of a tick: takes the entities of all bones that can do without.
pub fn fold(world: &mut World, plain: Local<Plain>) {
    if *world.resource::<Folding>() == Folding::Never {
        return;
    }
    let mut figures = world.query::<(Entity, &mut Bones)>();
    let open: Vec<Entity> = (figures.iter_mut(world))
        .filter_map(|(figure, mut bones)| std::mem::take(&mut bones.is_open).then_some(figure))
        .collect();
    if !open.is_empty() {
        mode::finish_easing(world);
    }
    for figure in open {
        let mut bones = world.get_mut::<Bones>(figure).expect("listed");
        let mut all = std::mem::take(&mut bones.all);
        let mut places = std::mem::take(&mut bones.places);
        let topmost: Vec<bool> = bones.skeleton.above.iter().map(Option::is_none).collect();
        let mut folded = HashSet::new();
        // Those below first.
        for (at, bone) in all.iter_mut().enumerate().rev() {
            let Bone::There(entity) = *bone else { continue };
            if world.get_entity(entity).is_err() {
                *bone = Bone::Gone;
                continue;
            }
            if plain.fits(world, entity, &folded) {
                folded.insert(entity);
                places.now[at] = *world.get(entity).expect("a plain one has a place");
                places.before[at] = places.now[at];
            }
        }
        for (at, bone) in all.iter_mut().enumerate().rev() {
            let Bone::There(entity) = *bone else { continue };
            if !folded.contains(&entity) {
                continue;
            }
            let mut old = world.entity_mut(entity);
            let on = old.get::<ChildOf>().map(ChildOf::parent);
            let id = old.get::<SceneId>().expect("a plain one has an id").0;
            let inner = old.take().expect("a plain one is of a file");
            old.despawn();
            let on = on.filter(|_| topmost[at]);
            *bone = Bone::Folded(Box::new(Folded { id, inner, on }));
            (world.resource_mut::<Ids>()).fold(id, Found::Folded { figure, at });
        }
        let mut bones = world.get_mut::<Bones>(figure).expect("listed");
        (bones.all, bones.places) = (all, places);
    }
}

/// On a part of a model that bends with its bones.
#[derive(Component)]
pub struct Skin {
    /// The entity with the `Bones`.
    pub figure: Entity,
    /// Their places among those, in the order in which the mesh names them. None: the model has no such bone.
    pub bones: Vec<Option<usize>>,
}

impl Skin {
    /// What each corner is multiplied with that hangs on one of its bones, in the order of the mesh. None for a bone that is
    /// not there.
    pub fn matrices<'a>(
        &'a self,
        bones: &'a Bones,
        binds: &'a [Mat4],
    ) -> impl Iterator<Item = Option<Mat4>> + 'a {
        let place = |bone: &Option<usize>| Some(bones.seen[(*bone)?]);
        let bones = self.bones.iter().map(place);
        bones.zip(binds).map(|(place, bind)| Some(place? * *bind))
    }
}

/// What keeps Bevy from looking for the bones of a skin that is ours: entities that are not there.
pub fn no_joints(count: usize) -> Vec<Entity> {
    vec![Entity::PLACEHOLDER; count]
}

pub fn plugin(app: &mut App) {
    let stay = std::env::var_os("LOCUS_BONES").is_some_and(|bones| bones == "entities");
    app.insert_resource(if stay { Folding::Never } else { default() })
        .add_systems(FixedFirst, |mut figures: Query<&mut Bones>| {
            figures.par_iter_mut().for_each(|mut bones| bones.rest());
        })
        .add_systems(
            PostUpdate,
            (
                see.after(TransformSystems::Propagate)
                    .before(VisibilitySystems::CalculateBounds),
                // Bevy's own for skins finds no bones, and leaves what it says of a mesh that has just been put there.
                surround
                    .in_set(VisibilitySystems::CalculateBounds)
                    .after(calculate_bounds),
            ),
        );
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(ExtractSchedule, give.after(extract_skins));
    }
}

impl Bones {
    /// Has nothing left to go from where they were to where they are.
    pub fn rest(&mut self) {
        self.places.before.clone_from(&self.places.now);
    }
}

pub fn see(
    mut figures: Query<&mut Bones>,
    places: Query<&GlobalTransform>,
    game: Res<Game>,
    waiting: Res<Waiting>,
    fixed: Res<Time<Fixed>>,
) {
    // As the entities that move are eased.
    let over = mode::ticks(&game, &waiting).then(|| fixed.overstep_fraction());
    figures.par_iter_mut().for_each(|mut bones| {
        let bones = &mut *bones;
        let place = |entity: Entity| places.get(entity).ok().map(GlobalTransform::affine);
        for (at, bone) in bones.all.iter().enumerate() {
            let seen = match bone {
                Bone::Gone => None,
                Bone::There(entity) => place(*entity),
                Bone::Folded(folded) => {
                    let above = match bones.skeleton.above[at] {
                        Some(above) => Some(bones.seen[above]),
                        None => folded.on.and_then(place),
                    };
                    let mut own = bones.places.now[at];
                    let before = &bones.places.before[at];
                    if let Some(over) = over.filter(|_| own != *before) {
                        own.translation = before.translation.lerp(own.translation, over);
                        own.rotation = before.rotation.slerp(own.rotation, over);
                    }
                    above.map(|above| above * own.compute_affine())
                }
            };
            if let Some(seen) = seen {
                bones.seen[at] = seen;
            }
        }
    });
}

/// The box around each part that bends, as Bevy has it for its own skins (bevy_mesh 0.20, `skinning.rs`, MIT or Apache-2.0):
/// that of the corners of every bone, moved with it.
fn surround(
    mut parts: Query<(&mut Aabb, &Mesh3d, &Skin, &SkinnedMesh, &GlobalTransform)>,
    figures: Query<&Bones>,
    meshes: Res<Assets<Mesh>>,
    binds: Res<Assets<SkinnedMeshInverseBindposes>>,
) {
    parts
        .par_iter_mut()
        .for_each(|(mut around, mesh, skin, own, place)| {
            let (Some(boxes), Ok(bones), Some(binds)) = (
                (meshes.get(mesh)).and_then(|mesh| mesh.skinned_mesh_bounds()),
                figures.get(skin.figure),
                binds.get(&own.inverse_bindposes),
            ) else {
                return;
            };
            let matrices: Vec<Option<Mat4>> = skin.matrices(bones, binds).collect();
            let inside = place.affine().inverse();
            let (mut least, mut most) = (Vec3A::INFINITY, Vec3A::NEG_INFINITY);
            for (bone, own) in boxes.iter() {
                if let Some(Some(matrix)) = matrices.get(usize::from(bone.0)) {
                    let to = inside * Affine3A::from_mat4(*matrix);
                    let middle = to.transform_point3a(own.center.into());
                    let half = to.matrix3.abs() * Vec3A::from(own.half_size);
                    least = least.min(middle - half);
                    most = most.max(middle + half);
                }
            }
            if least.cmple(most).all() {
                around.set_if_neq(Aabb::from_min_max(least.into(), most.into()));
            }
        });
}

/// Puts the matrices of our skins where Bevy has kept room for them.
fn give(
    mut uniforms: ResMut<SkinUniforms>,
    skins: Extract<Query<(Entity, &Skin, &SkinnedMesh)>>,
    figures: Extract<Query<&Bones>>,
    binds: Extract<Res<Assets<SkinnedMeshInverseBindposes>>>,
) {
    for (entity, skin, own) in &skins {
        // Not one that nobody sees.
        let Some(first) = uniforms.skin_byte_offset(entity.into()) else {
            continue;
        };
        if let (Ok(bones), Some(binds)) =
            (figures.get(skin.figure), binds.get(&own.inverse_bindposes))
        {
            let room = &mut uniforms.current_staging_buffer[first.index() as usize..];
            for (to, matrix) in room.iter_mut().zip(skin.matrices(bones, binds)) {
                *to = matrix.unwrap_or(*to);
            }
        }
    }
}
