//! The bones of a model as one: a figure of 400 bones has one component with the places of all of them, which its skins are
//! drawn from.

//!
//! Bevy takes the matrices of a skin from an entity for each bone. Of its own way only two things are used, both public:
//! where it has put a skin in its buffer (`SkinUniforms::skin_byte_offset`), and that buffer (`current_staging_buffer`), into
//! which `give` writes after Bevy did (`extract_skins`). They are to be looked at with each new version of Bevy.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{VisibilitySystems, calculate_bounds};
use bevy::gltf::gltf;
use bevy::math::{Affine3A, Vec3A};
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::pbr::{SkinUniforms, extract_skins};
use bevy::prelude::*;
use bevy::render::{Extract, ExtractSchedule, RenderApp};
use locus_protocol::Id;

/// The bones of a model's file, those above first.
pub struct Skeleton {
    /// Their ids in the file.
    keys: Vec<Id>,
    at: HashMap<Id, usize>,
}

impl Skeleton {
    /// Of the nodes in `keys`, each after the one above it, those that a skin of the file names. None without a skin.
    pub fn read(gltf: &gltf::Gltf, nodes: impl Iterator<Item = (usize, Id)>) -> Option<Arc<Self>> {
        let mut is_bone = vec![false; gltf.nodes().len()];
        for bone in gltf.skins().flat_map(|skin| skin.joints()) {
            is_bone[bone.index()] = true;
        }
        let keys: Vec<Id> = nodes
            .filter(|(node, _)| is_bone[*node])
            .map(|(_, key)| key)
            .collect();
        let at = keys.iter().enumerate().map(|(at, key)| (*key, at));
        let at = at.collect();
        (!keys.is_empty()).then(|| Arc::new(Self { keys, at }))
    }

    /// The place of a bone among them, by its id in the file.
    pub fn at(&self, key: Id) -> Option<usize> {
        self.at.get(&key).copied()
    }
}

/// On an entity with a `Model` that has a skin.
#[derive(Component)]
pub struct Bones {
    pub skeleton: Arc<Skeleton>,
    /// None: the game took it away.
    entities: Vec<Option<Entity>>,
    /// Where each is in the world as it is seen in this frame. One that is taken away stays where it was.
    pub seen: Vec<Affine3A>,
}

impl Bones {
    pub fn new(skeleton: Arc<Skeleton>, entity: impl Fn(Id) -> Option<Entity>) -> Self {
        Self {
            entities: skeleton.keys.iter().map(|key| entity(*key)).collect(),
            seen: vec![Affine3A::IDENTITY; skeleton.keys.len()],
            skeleton,
        }
    }

    pub fn entity(&self, at: usize) -> Option<Entity> {
        self.entities[at]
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
    app.add_systems(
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

pub fn see(mut figures: Query<&mut Bones>, places: Query<&GlobalTransform>) {
    figures.par_iter_mut().for_each(|mut bones| {
        let Bones { entities, seen, .. } = &mut *bones;
        for (entity, seen) in entities.iter().zip(seen) {
            if let Some(place) = entity.and_then(|entity| places.get(entity).ok()) {
                *seen = place.affine();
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
