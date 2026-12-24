//! Light that bounces, followed by rays on a GPU that can do that: `rays` of the `Environment`. The lamps, the sun and their
//! shadows stay as they are. In place of the same light of the sky everywhere, each spot gets what really comes to it: less of
//! the sky indoors, and light that a sunlit wall or a lamp sends on, in its colour. What the rays meet is held by Bevy's
//! `bevy_solari`; this says what is there to be met, and `draw` follows them.

mod draw;
#[cfg(all(feature = "dlss", not(feature = "force_disable_dlss")))]
mod guides;

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::pbr::DefaultOpaqueRendererMethod;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::renderer::RenderDevice;
use bevy::solari::SolariPlugins;
use bevy::solari::scene::{RaytracingMesh3d, RaytracingScenePlugin};

use crate::Screen;
use crate::afar::Painted;
use crate::cloth;
use crate::environment::{Can, Rays};
use crate::levels::{Far, Levels};
use crate::terrain::{self, GroundMaterial};

/// What is farther than this from the camera is met by no ray, in metres: from there on there is only sky.
const REACH: f32 = 120.0;
/// So far off a simpler mesh may be that rays meet in place of what is seen, in metres.
const BLUR: f32 = 0.01;

/// The meshes as rays meet them, by those that are seen. None for one that no ray can meet.
#[derive(Resource, Default)]
struct Casts(HashMap<AssetId<Mesh>, Option<Handle<Mesh>>>);

pub struct RaysPlugin;

impl Plugin for RaysPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(RaytracingScenePlugin)
            .init_resource::<Casts>()
            .add_systems(
                PostUpdate,
                (
                    paint,
                    forget,
                    (hint, terrain::cast::lay, gather).run_if(any_with_component::<Rays>),
                )
                    .chain()
                    .after(TransformSystems::Propagate)
                    .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            );
        // It was stiff until the game began.
        app.add_observer(|worn: On<Insert<cloth::Worn>>, mut commands: Commands| {
            commands
                .entity(worn.entity)
                .try_remove::<RaytracingMesh3d>();
        });
        draw::build(app);
        #[cfg(all(feature = "dlss", not(feature = "force_disable_dlss")))]
        guides::build(app);
    }

    fn finish(&self, app: &mut App) {
        let device = app.world().get_resource::<RenderDevice>();
        let can = device.is_some_and(|gpu| {
            gpu.features()
                .contains(SolariPlugins::required_wgpu_features())
        });
        app.world_mut().resource_mut::<Can>().rays = can;
        if can {
            draw::finish(app);
            #[cfg(all(feature = "dlss", not(feature = "force_disable_dlss")))]
            guides::finish(app);
        }
    }
}

/// Has all that is solid drawn in the way that the light needs, or again in the plain one: what its material is first, and
/// the light on it afterwards.
fn paint(
    on: Query<(), With<Rays>>,
    mut was_on: Local<bool>,
    mut method: ResMut<DefaultOpaqueRendererMethod>,
    mut plain: ResMut<Assets<StandardMaterial>>,
    mut grounds: ResMut<Assets<GroundMaterial>>,
    mut shown: Query<&mut MeshMaterial3d<StandardMaterial>>,
    mut lands: Query<&mut MeshMaterial3d<GroundMaterial>>,
) {
    let is_on = !on.is_empty();
    if std::mem::replace(&mut *was_on, is_on) == is_on {
        return;
    }
    *method = match is_on {
        true => DefaultOpaqueRendererMethod::deferred(),
        false => DefaultOpaqueRendererMethod::forward(),
    };
    // Bevy asks for it when it takes a material over.
    plain.iter_mut().for_each(drop);
    grounds.iter_mut().for_each(drop);
    shown
        .iter_mut()
        .for_each(|mut material| material.set_changed());
    lands
        .iter_mut()
        .for_each(|mut material| material.set_changed());
}

/// A glimmer far below everything: without a light and a mesh, Solari has nothing for the rays to begin with.
fn hint(
    mut is_there: Local<bool>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    if std::mem::replace(&mut *is_there, true) {
        return;
    }
    let glimmer = Triangle3d::new(Vec3::ZERO, Vec3::X * 0.01, Vec3::Z * 0.01);
    let mesh = cast(&Mesh::from(glimmer)).expect("a triangle is a mesh");
    commands.spawn((
        RaytracingMesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(StandardMaterial {
            emissive: LinearRgba::rgb(0.001, 0.001, 0.001),
            ..default()
        })),
        Transform::from_xyz(0.0, -5000.0, 0.0),
    ));
}

fn forget(mut casts: ResMut<Casts>, mut news: MessageReader<AssetEvent<Mesh>>) {
    for new in news.read() {
        if let AssetEvent::Modified { id } | AssetEvent::Removed { id } = new {
            casts.0.remove(id);
        }
    }
}

type OfThing<'a> = (
    Entity,
    &'a Mesh3d,
    Option<&'a Levels>,
    &'a MeshMaterial3d<StandardMaterial>,
    &'a GlobalTransform,
    &'a InheritedVisibility,
    Option<&'a RenderLayers>,
    Option<&'a RaytracingMesh3d>,
);
/// What moves its corners, or stands for others, is met by none.
type IsStiff = (
    Without<SkinnedMesh>,
    Without<Painted>,
    Without<Far>,
    (Without<cloth::Worn>, Without<cloth::Shown>),
);

/// Says what the rays can meet: all that is near, solid and stiff.
fn gather(
    screen: Res<Screen>,
    eyes: Query<&GlobalTransform, With<Rays>>,
    things: Query<OfThing, IsStiff>,
    materials: Res<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut casts: ResMut<Casts>,
    mut commands: Commands,
) {
    // So many are worked up in a frame. Without an audience all, as a picture is to be complete.
    let mut left = match *screen {
        Screen::Headless => usize::MAX,
        Screen::Window | Screen::Editor | Screen::NoGpu => 16,
    };
    for (entity, mesh, levels, material, place, visible, layers, now) in &things {
        let is_near = |eye: &GlobalTransform| {
            // Something large reaches farther than its middle.
            let size = place.compute_transform().scale.max_element();
            eye.translation().distance(place.translation()) < REACH + size
        };
        let is_solid = || {
            let look = materials.get(&material.0);
            look.is_some_and(|look| {
                matches!(look.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_))
            })
        };
        let is_met = visible.get() && layers.is_none() && eyes.iter().any(is_near) && is_solid();
        if !is_met {
            if now.is_some() {
                commands.entity(entity).try_remove::<RaytracingMesh3d>();
            }
            continue;
        }
        let seen = levels.map_or(&mesh.0, |levels| levels.within(BLUR));
        let known = match casts.0.get(&seen.id()) {
            Some(known) => known.clone(),
            None if left == 0 => continue,
            None => {
                left -= 1;
                let Some(own) = meshes.get(seen) else {
                    continue;
                };
                let made = cast(own).map(|made| meshes.add(made));
                casts.0.insert(seen.id(), made.clone());
                made
            }
        };
        if let Some(mesh) = known.filter(|mesh| now.is_none_or(|now| now.0 != *mesh)) {
            commands.entity(entity).try_insert(RaytracingMesh3d(mesh));
        }
    }
}

/// A mesh laid out as Solari reads it.
pub fn cast(mesh: &Mesh) -> Option<Mesh> {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return None;
    }
    let places = mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()?;
    let places = places.as_float3()?.to_vec();
    let count = places.len();
    let indices: Vec<u32> = match mesh.try_indices() {
        Ok(indices) => indices.iter().map(|index| index as u32).collect(),
        Err(_) => (0..count as u32).collect(),
    };
    let uvs = match mesh.try_attribute(Mesh::ATTRIBUTE_UV_0) {
        Ok(VertexAttributeValues::Float32x2(uvs)) => uvs.clone(),
        _ => vec![[0.0; 2]; count],
    };
    let normals = mesh.try_attribute(Mesh::ATTRIBUTE_NORMAL).ok();
    let normals = normals.and_then(|normals| Some(normals.as_float3()?.to_vec()));
    let mut made = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, places)
    .with_inserted_indices(Indices::U32(indices));
    match normals {
        Some(normals) => made.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals),
        None => made.compute_smooth_normals(),
    }
    // Only a normal map would need the right ones, which nobody sees in light that has bounced.
    let tangents = vec![[1.0, 0.0, 0.0, 1.0]; count];
    Some(
        made.with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tangents),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Solari reads the corners as 48 bytes each, whatever a mesh is made of.
    #[test]
    fn every_mesh_is_laid_out_as_solari_reads_it() {
        let whole = Mesh::from(Cuboid::default());
        let bare = Mesh::new(PrimitiveTopology::TriangleList, default()).with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
        );
        let colored = (whole.clone())
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_COLOR,
                vec![[1.0; 4]; whole.count_vertices()],
            )
            .with_inserted_indices(Indices::U16((0..24).collect()));
        for mesh in [whole, bare, colored] {
            let cast = cast(&mesh).expect("it has triangles");
            let layout: Vec<_> = (cast.attributes())
                .map(|(attribute, values)| (attribute.id, values.len()))
                .collect();
            let count = mesh.count_vertices();
            let right = [
                Mesh::ATTRIBUTE_POSITION,
                Mesh::ATTRIBUTE_NORMAL,
                Mesh::ATTRIBUTE_UV_0,
                Mesh::ATTRIBUTE_TANGENT,
            ];
            assert_eq!(layout, right.map(|attribute| (attribute.id, count)));
            assert!(matches!(cast.indices(), Some(Indices::U32(_))));
            let normals = cast.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap();
            let normals = normals.as_float3().unwrap();
            assert!(
                normals
                    .iter()
                    .all(|normal| Vec3::from(*normal).is_normalized())
            );
        }
        let lines = Mesh::new(PrimitiveTopology::LineList, default());
        assert!(cast(&lines).is_none());
    }
}
