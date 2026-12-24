//! The ground around an effect as its particles know it: a square of heights, by rays from above. The squares of all effects
//! lie in one picture, so that the GPU need not take another one when an effect begins or moves.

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
const SQUARES: u32 = 16;

pub fn picture() -> Image {
    let side = PATCH * SQUARES;
    let size = Extent3d {
        width: side,
        height: side,
        depth_or_array_layers: 1,
    };
    let none = f16::ZERO.to_le_bytes();
    let of = TextureFormat::R16Float;
    Image::new_fill(
        size,
        TextureDimension::D2,
        &none,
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

pub struct Square(u32);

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
    let upload = Upload {
        picture: picture.clone(),
        from: square.at(),
        side: PATCH,
        texels: texels.collect(),
    };
    world.resource_mut::<Uploads>().0.push(upload);
    corner
}
