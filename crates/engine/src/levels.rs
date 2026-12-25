//! Models from farther away, with fewer triangles: the cooker makes those meshes (`locus_cook`), and here one is chosen for
//! each part and each frame, the coarsest of which nobody can tell that it is not the first. A figure with bones becomes one
//! mesh far away, in place of all its parts. Only what is drawn changes: what a scene is, and what bodies and commands know
//! of a mesh, is always the first.

use std::sync::Arc;

use bevy::asset::LoadContext;
use bevy::camera::visibility::{RenderLayers, VisibilitySystems};
use bevy::gltf::GltfAssetLabel;
use bevy::gltf::gltf;
use bevy::math::Affine3A;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use serde::Deserialize;

use crate::bones::{self, Bones, Skin};
use crate::cameras::Alone;
use crate::cloth::Draped;
use crate::material;

/// How far, in pixels, a part may be from where the first mesh would be.
const PIXELS: f32 = 0.7;

/// The ball around a mesh, in its own units.
#[derive(Clone, Copy, Reflect, Debug, Default)]
struct Ball {
    middle: Vec3,
    radius: f32,
}

impl Ball {
    fn of(primitive: &gltf::Primitive) -> Self {
        let around = primitive.bounding_box();
        let [low, high] = [around.min, around.max].map(Vec3::from);
        Self {
            middle: low.midpoint(high),
            radius: low.distance(high) / 2.0,
        }
    }
}

/// The meshes of a part, the finest first, each with how far it is from that one. Copies of a `Scatter` share them.
#[derive(Component, Reflect, Clone)]
#[reflect(Component)]
pub struct Levels(Arc<Meshes>);

#[derive(Clone, TypePath)]
struct Meshes {
    all: Vec<(Handle<Mesh>, f32)>,
    ball: Ball,
}

impl Levels {
    /// The mesh that the part is.
    pub fn first(&self) -> &Handle<Mesh> {
        &self.0.all[0].0
    }

    /// The simplest that is not farther off than this.
    #[cfg(not(target_os = "android"))]
    pub fn within(&self, error: f32) -> &Handle<Mesh> {
        let mut all = self.0.all.iter().rev();
        let (mesh, _) = (all.find(|(_, own)| *own <= error)).expect("the first is itself");
        mesh
    }

    /// The same with other meshes, such as ones that are laid out for a material.
    pub fn with(&self, mut other: impl FnMut(&Handle<Mesh>) -> Handle<Mesh>) -> Self {
        let all = (self.0.all.iter())
            .map(|(mesh, error)| (other(mesh), *error))
            .collect();
        Self(Arc::new(Meshes {
            all,
            ball: self.0.ball,
        }))
    }
}

/// On a mesh that stands for the other parts of a figure when it is far away.
#[derive(Component, Reflect)]
#[reflect(Component)]
#[require(RenderLayers = RenderLayers::none())]
pub struct Far {
    error: f32,
    ball: Ball,
    #[entities]
    pub stands_for: Vec<Entity>,
}

/// What the cooker says of a primitive, or of the node of a `Far`, in the `extras` of the file.
#[derive(Deserialize)]
#[serde(untagged)]
pub enum Said {
    /// The index of each mesh, and its error.
    Levels { levels: Vec<(usize, f32)> },
    /// The nodes by their indices.
    Far { far: f32, stands_for: Vec<usize> },
}

impl Said {
    pub fn of(extras: &gltf::json::Extras) -> Option<Self> {
        #[derive(Deserialize)]
        struct Own {
            locus: Said,
        }
        let own: Own = serde_json::from_str(extras.as_ref()?.get()).ok()?;
        Some(own.locus)
    }
}

/// The levels of a primitive whose own mesh is given, if the cooker made any.
pub fn read(
    context: &mut LoadContext,
    primitive: &gltf::Primitive,
    own: Handle<Mesh>,
) -> Option<Levels> {
    let Said::Levels { levels } = Said::of(primitive.extras())? else {
        return None;
    };
    let others = levels.into_iter().map(|(mesh, error)| {
        let label = GltfAssetLabel::Primitive { mesh, primitive: 0 };
        (context.get_label_handle(label.to_string()), error)
    });
    Some(Levels(Arc::new(Meshes {
        all: [(own, 0.0)].into_iter().chain(others).collect(),
        ball: Ball::of(primitive),
    })))
}

/// Marks the mesh that stands for others.
pub fn far(mesh: &mut EntityWorldMut, error: f32, stands_for: Vec<Entity>) {
    let around = mesh.get::<bevy::camera::primitives::Aabb>();
    let ball = around.map_or(Ball::default(), |around| Ball {
        middle: around.center.into(),
        radius: around.half_extents.length(),
    });
    mesh.insert(Far {
        error,
        ball,
        stands_for,
    });
}

pub fn plugin(app: &mut App) {
    app.register_type::<Levels>()
        .register_type::<Far>()
        .add_systems(
            PostUpdate,
            choose
                .after(bones::see)
                .after(VisibilitySystems::VisibilityPropagate)
                .before(VisibilitySystems::CalculateBounds)
                .before(VisibilitySystems::CheckVisibility),
        );
}

/// A camera: where it is, and how many pixels a metre has one metre in front of it, or everywhere.
struct Eye {
    at: Vec3,
    pixels: f32,
    is_flat: bool,
}

/// Where a mesh is: what its corners are multiplied with.
type Placed<'a> = (&'a GlobalTransform, Option<(&'a Skin, &'a SkinnedMesh)>);

/// The pixels that a unit of a mesh has at most.
fn size(
    eyes: &[Eye],
    ball: Ball,
    (place, skin): Placed,
    figures: &Query<&Bones>,
    binds: &Assets<SkinnedMeshInverseBindposes>,
) -> f32 {
    let bone = skin.and_then(|(skin, own)| {
        let binds = binds.get(&own.inverse_bindposes)?;
        let first = skin.matrices(figures.get(skin.figure).ok()?, binds).next();
        Some(Affine3A::from_mat4(first??))
    });
    let place = bone.unwrap_or(place.affine());
    let axes = [place.x_axis, place.y_axis, place.z_axis];
    let scale = (axes.iter()).fold(0.0, |most: f32, axis| most.max(axis.length()));
    let at = place.transform_point3(ball.middle);
    let seen = eyes.iter().map(|eye| match eye.is_flat {
        true => eye.pixels,
        false => eye.pixels / (eye.at.distance(at) - ball.radius * scale).max(0.01),
    });
    seen.fold(0.0, f32::max) * scale
}

type OfParts<'a> = (
    &'a Levels,
    &'a mut Mesh3d,
    &'a GlobalTransform,
    Option<(&'a Skin, &'a SkinnedMesh)>,
);

type OfFigure<'a> = (
    Entity,
    &'a Far,
    &'a GlobalTransform,
    Option<(&'a Skin, &'a SkinnedMesh)>,
    Has<RenderLayers>,
);

pub fn choose(
    cameras: Query<(&Camera, &GlobalTransform, Has<Alone>), With<Camera3d>>,
    mut parts: Query<OfParts>,
    figures: Query<OfFigure>,
    looks: Query<(&InheritedVisibility, Has<material::Own>, Has<Draped>)>,
    bones: Query<&Bones>,
    binds: Res<Assets<SkinnedMeshInverseBindposes>>,
    mut commands: Commands,
) {
    let eyes: Vec<Eye> = (cameras.iter())
        .filter(|(camera, ..)| camera.is_active)
        .filter_map(|(camera, place, is_alone)| {
            let lens = camera.clip_from_view();
            let pixels = lens.y_axis.y * camera.physical_viewport_size()?.y as f32 / 2.0;
            Some(Eye {
                at: place.translation(),
                // A film sees a figure from one side after the other. In the first frame with another mesh a skin with
                // shape keys is torn, so it keeps to the finest.
                pixels: if is_alone { f32::INFINITY } else { pixels },
                is_flat: lens.w_axis.w == 1.0,
            })
        })
        .collect();
    let error_of = |ball, placed| match eyes.is_empty() {
        // Nobody looks, and the next one may from anywhere.
        true => f32::INFINITY,
        false => size(&eyes, ball, placed, &bones, &binds),
    };
    parts
        .par_iter_mut()
        .for_each(|(levels, mut mesh, place, skin)| {
            let pixels = error_of(levels.0.ball, (place, skin));
            let mut levels = levels.0.all.iter().rev();
            let fits = levels.find(|(_, error)| *error == 0.0 || error * pixels <= PIXELS);
            let (level, _) = fits.expect("the first is itself");
            if mesh.0 != *level {
                mesh.0 = level.clone();
            }
        });
    for (entity, far, place, skin, is_hidden) in &figures {
        // Not when the game hides a piece of it or gives one another material, or one is cloth.
        let is_whole = || {
            let mut parts = far.stands_for.iter().map(|part| looks.get(*part));
            parts.all(|part| {
                part.is_ok_and(|(visible, is_other, is_cloth)| {
                    visible.get() && !is_other && !is_cloth
                })
            })
        };
        let is_far = far.error * error_of(far.ball, (place, skin)) <= PIXELS && is_whole();
        if is_far != is_hidden {
            continue;
        }
        let parts = far.stands_for.iter().copied();
        for (entity, hides) in (parts.map(|part| (part, is_far))).chain([(entity, !is_far)]) {
            let Ok(mut entity) = commands.get_entity(entity) else {
                continue;
            };
            // Not by its `Visibility`: to all who ask, it is there to be seen.
            match hides {
                true => entity.try_insert(RenderLayers::none()),
                false => entity.try_remove::<RenderLayers>(),
            };
        }
    }
}
