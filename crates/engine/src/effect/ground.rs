//! What stands around an effect as its particles know it, by rays: the ground as a square of heights, from above; and walls
//! and ceilings as a square of planes, one for each direction from the effect. The squares of all effects lie in one picture, so that the GPU need not take another one when an effect begins or moves.

use avian3d::prelude::{ColliderOf, RigidBody, Sensor, SpatialQuery, SpatialQueryFilter};
use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::SystemState;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use half::f16;

use crate::terrain::upload::{Upload, Uploads};

/// Heights to a side.
pub const PATCH: u32 = 32;
/// Squares to a side of the picture.
pub const SQUARES: u32 = 16;
/// Of the picture of heights, and of that of planes.
pub const FORMS: [TextureFormat; 2] = [TextureFormat::R16Float, TextureFormat::Rgba16Float];

pub fn picture(of: TextureFormat) -> Image {
    let side = PATCH * SQUARES;
    let size = Extent3d {
        width: side,
        height: side,
        depth_or_array_layers: 1,
    };
    Image::new_fill(
        size,
        TextureDimension::D2,
        &[0; 8][..of.block_copy_size(None).expect("a plain format") as usize],
        of,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// The squares that are in use.
#[derive(Default)]
pub struct Squares(Vec<bool>);

impl Squares {
    pub fn take(&mut self) -> Option<Square> {
        let free = self.0.iter().position(|taken| !taken);
        let free = free.unwrap_or(self.0.len());
        if free == (SQUARES * SQUARES) as usize {
            return None;
        }
        self.0.resize(self.0.len().max(free + 1), true);
        self.0[free] = true;
        Some(Square(free as u32))
    }

    pub fn give_back(&mut self, Square(square): Square) {
        self.0[square as usize] = false;
    }
}

pub struct Square(pub u32);

impl Square {
    /// Its first texel.
    pub fn at(&self) -> UVec2 {
        uvec2(self.0 % SQUARES, self.0 / SQUARES) * PATCH
    }
}

/// Whether something is there for good. What moves would be long gone from where it was measured, and whoever stirs up dust
/// is not to darken all of it.
pub fn stays(world: &World, entity: Entity) -> bool {
    let body = world.get::<ColliderOf>(entity);
    let body = body.and_then(|of| world.get::<RigidBody>(of.body));
    body.is_none_or(RigidBody::is_static) && world.get::<Sensor>(entity).is_none()
}

/// Measures the ground around a place, `wide` metres to each side, and returns the corner of the square.
pub fn measure(
    world: &mut World,
    picture: &Handle<Image>,
    square: &Square,
    around: Vec3,
    wide: f32,
) -> Vec3 {
    /// It may rise so far above the effect, as steps behind it do. A ceiling is not to be taken for ground.
    const ABOVE: f32 = 0.6;
    const BELOW: f32 = 20.0;
    /// Where there is none.
    const NONE: f32 = -1000.0;
    let corner = around - vec3(wide, 0.0, wide);
    let cell = 2.0 * wide / PATCH as f32;
    let mut state = SystemState::<SpatialQuery>::new(world);
    let world_now = &*world;
    let bodies = state.get(world_now).expect("the engine has physics");
    let all = SpatialQueryFilter::default();
    let heights = (0..PATCH * PATCH).map(|texel| {
        let at = (uvec2(texel % PATCH, texel / PATCH).as_vec2() + 0.5) * cell;
        let from = corner + vec3(at.x, ABOVE, at.y);
        let hit = bodies.cast_ray_predicate(from, Dir3::NEG_Y, BELOW, true, &all, &|entity| {
            stays(world_now, entity)
        });
        hit.map_or(NONE, |hit| ABOVE - hit.distance)
    });
    let texels = heights.flat_map(|height| f16::from_f32(height).to_le_bytes());
    let texels = texels.collect();
    send(world, picture, square, texels);
    corner
}

fn send(world: &mut World, picture: &Handle<Image>, square: &Square, texels: Vec<u8>) {
    let upload = Upload {
        picture: picture.clone(),
        from: square.at(),
        side: PATCH,
        texels,
    };
    world.resource_mut::<Uploads>().0.push(upload);
}

/// The direction of a texel: an octahedron unfolded to a square, Y in its middle. `update.wgsl` has the way back.
fn direction(texel: u32) -> Dir3 {
    let at = uvec2(texel % PATCH, texel / PATCH).as_vec2() + 0.5;
    let at = at * 2.0 / PATCH as f32 - 1.0;
    let up = 1.0 - at.x.abs() - at.y.abs();
    let flat = match up >= 0.0 {
        true => at,
        false => (1.0 - at.yx().abs()) * at.signum(),
    };
    Dir3::new(vec3(flat.x, up, flat.y)).expect("no texel is in the middle of nothing")
}

/// Measures the walls that are seen from a place, up to so far: for each direction the way out of the wall, and how far
/// the place is before it, below zero. Nothing but zeros where there is none.
pub fn measure_walls(
    world: &mut World,
    picture: &Handle<Image>,
    square: &Square,
    eye: Vec3,
    reach: f32,
) {
    let mut state = SystemState::<SpatialQuery>::new(world);
    let world_now = &*world;
    let bodies = state.get(world_now).expect("the engine has physics");
    let all = SpatialQueryFilter::default();
    let planes = (0..PATCH * PATCH).map(|texel| {
        let towards = direction(texel);
        let hit = bodies.cast_ray_predicate(eye, towards, reach, false, &all, &|entity| {
            stays(world_now, entity)
        });
        // From inside of something, such as a brazier, one sees the back of its walls. They let through.
        let faces = hit.filter(|hit| hit.normal.dot(*towards) < 0.0);
        faces.map_or(Vec4::ZERO, |hit| {
            hit.normal.extend(hit.normal.dot(*towards) * hit.distance)
        })
    });
    let texels = planes.flat_map(|plane| {
        plane
            .to_array()
            .map(|part| f16::from_f32(part).to_le_bytes())
    });
    let texels = texels.flatten().collect();
    send(world, picture, square, texels);
}
