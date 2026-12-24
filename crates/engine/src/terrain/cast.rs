//! The ground as rays meet it (`rays`): what is near the camera, as a mesh of its own. The one that is seen gets its heights
//! only on the GPU, and from there no ray can have them.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::solari::scene::RaytracingMesh3d;

use super::{Ground, Lands, Plot, looks};
use crate::afar::{Painted, Studio};
use crate::environment::Rays;
use crate::model::Part;

/// So far from the camera it goes, in metres, and so far that goes before it is made anew.
const REACH: f32 = 128.0;
const MOVED: f32 = 32.0;
/// Of its squares, where the ground has finer ones.
const STEP: f32 = 2.0;

/// The mesh of a ground, and for what it was made.
#[derive(Component)]
pub struct Cast {
    ground: Ground,
    around: IVec2,
    entity: Entity,
}

pub fn lay(world: &mut World) {
    let mut eyes = world.query_filtered::<&GlobalTransform, With<Rays>>();
    let Some(eye) = eyes.iter(world).next().map(GlobalTransform::translation) else {
        return;
    };
    let mut grounds = world.query::<(Entity, &Ground, &GlobalTransform, Option<&Cast>)>();
    let stale: Vec<(Entity, Ground, IVec2, Option<Entity>)> = (grounds.iter(world))
        .filter_map(|(entity, ground, place, cast)| {
            let at = place.affine().inverse().transform_point3(eye).xz();
            let around = (at / MOVED).round().as_ivec2();
            let is_right = cast.is_some_and(|cast| cast.ground == *ground && cast.around == around);
            (!is_right).then(|| (entity, *ground, around, cast.map(|cast| cast.entity)))
        })
        .collect();
    for (entity, ground, around, old) in stale {
        if let Some(old) = old {
            world.despawn(old);
        }
        let lands = world.resource::<Lands>();
        let Some(land) = lands.get(&ground) else {
            continue;
        };
        let mut studio = Studio::new(world);
        let registry = studio.registry.clone();
        let looks: Vec<_> = looks(
            &land.version.terrain,
            &studio.project.clone(),
            &registry.read(),
        )
        .map(Result::unwrap_or_default)
        .collect();
        let colors: Vec<Vec3> = looks.iter().map(|look| studio.mean(look)).collect();
        let made = near(land.plot(), around.as_vec2() * MOVED, &colors);
        let mut below = world.spawn((Part, Painted, Transform::default(), Visibility::default()));
        below.insert(ChildOf(entity));
        let entity_below = below.id();
        if let Some((mesh, colors)) = made {
            let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
            let colors = world.resource_mut::<Assets<Image>>().add(colors);
            let look = StandardMaterial {
                base_color_texture: Some(colors),
                perceptual_roughness: 0.9,
                ..default()
            };
            let look = world.resource_mut::<Assets<StandardMaterial>>().add(look);
            (world.entity_mut(entity_below)).insert((RaytracingMesh3d(mesh), MeshMaterial3d(look)));
        }
        world.entity_mut(entity).insert(Cast {
            ground,
            around,
            entity: entity_below,
        });
    }
}

/// The ground around a place, with the mean colours of its surfaces as a picture. None if none of it is there.
fn near(plot: Plot, around: Vec2, colors: &[Vec3]) -> Option<(Mesh, Image)> {
    let field = plot.field;
    let step = field.step();
    let squares = (STEP / step.min_element()).ceil().max(1.0) as i32;
    let cell = |at: Vec2| {
        ((at + field.size / 2.0) / step / squares as f32)
            .round()
            .as_ivec2()
    };
    let last = IVec2::splat(field.cells as i32 / squares);
    let from = cell(around - REACH).clamp(IVec2::ZERO, last);
    let to = cell(around + REACH).clamp(IVec2::ZERO, last);
    let side = to - from + 1;
    if side.min_element() < 2 {
        return None;
    }
    let (mut places, mut normals, mut uvs) = (Vec::new(), Vec::new(), Vec::new());
    let mut texels = Vec::new();
    for z in 0..side.y {
        for x in 0..side.x {
            let at = (from + ivec2(x, z)) * squares;
            let flat = at.as_vec2() * step - field.size / 2.0;
            let height = |by: IVec2| field.height(at.x + by.x, at.y + by.y);
            let rise = |along: IVec2| height(along) - height(-along);
            let slope = vec2(rise(IVec2::X), rise(IVec2::Y)) / (2.0 * step);
            places.push([flat.x, height(IVec2::ZERO), flat.y]);
            normals.push(vec3(-slope.x, 1.0, -slope.y).normalize().to_array());
            uvs.push(((vec2(x as f32, z as f32) + 0.5) / side.as_vec2()).to_array());
            let shares = colors.iter().enumerate();
            let color = shares.map(|(surface, color)| *color * plot.share(flat, surface as u32));
            let color: Vec3 = color.sum();
            let color = Color::from(LinearRgba::from_vec3(color));
            texels.extend(color.to_srgba().to_u8_array());
        }
    }
    let mut indices = Vec::new();
    for z in 0..side.y - 1 {
        for x in 0..side.x - 1 {
            let corner = |x: i32, z: i32| (z * side.x + x) as u32;
            let [a, b] = [corner(x, z), corner(x + 1, z)];
            let [c, d] = [corner(x, z + 1), corner(x + 1, z + 1)];
            indices.extend([a, c, b, b, c, d]);
        }
    }
    let tangents = vec![[1.0, 0.0, 0.0, 1.0]; places.len()];
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, places)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tangents)
    .with_inserted_indices(Indices::U32(indices));
    let size = Extent3d {
        width: side.x as u32,
        height: side.y as u32,
        depth_or_array_layers: 1,
    };
    let colors = Image::new(
        size,
        TextureDimension::D2,
        texels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    Some((mesh, colors))
}
