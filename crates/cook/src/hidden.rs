//! Which triangles nobody sees. With fewer triangles a surface moves a little, and what lies just below comes through: the
//! lining of a shirt through the shirt, a body through its clothes. So it is left out of what is made for far away.

use parry3d::math::Vector;
use parry3d::query::{Ray, RayCast};
use parry3d::shape::TriMesh;
use rayon::prelude::*;

pub struct Form {
    mesh: TriMesh,
    size: f32,
}

/// Spread evenly over a ball: Fibonacci's spiral.
fn directions() -> impl Iterator<Item = Vector> {
    const COUNT: u32 = 48;
    let turn = std::f32::consts::PI * (5.0_f32.sqrt() - 1.0);
    (0..COUNT).map(move |at| {
        let y = 1.0 - (at as f32 + 0.5) * 2.0 / COUNT as f32;
        let (sin, cos) = (turn * at as f32).sin_cos();
        let around = (1.0 - y * y).sqrt();
        Vector::new(cos * around, y, sin * around)
    })
}

impl Form {
    /// None if there is nothing to it.
    pub fn new(places: impl Iterator<Item = [f32; 3]>, indices: &[u32]) -> Option<Self> {
        let places: Vec<Vector> = places.map(Vector::from).collect();
        let mesh = TriMesh::new(places, indices.as_chunks().0.to_vec()).ok()?;
        let size = mesh.local_aabb().half_extents().length();
        (size.is_finite() && size > 0.0).then_some(Self { mesh, size })
    }

    /// The middle of a triangle and where it faces, unless it is but a line.
    fn faces(&self, triangle: u32) -> Option<(Vector, Vector)> {
        let triangle = self.mesh.triangle(triangle);
        Some((triangle.center(), triangle.normal()?))
    }

    /// How much of the sky a triangle sees on the side of `normal`, from 0 to 1.
    fn sky(&self, middle: Vector, normal: Vector) -> f32 {
        let from = middle + normal * self.size * 1e-4;
        let (mut all, mut open) = (0, 0);
        for direction in directions().filter(|direction| direction.dot(normal) > 0.1) {
            all += 1;
            open +=
                u32::from(!(self.mesh).intersects_local_ray(&Ray::new(from, direction), f32::MAX));
        }
        open as f32 / all.max(1) as f32
    }

    /// Whether a triangle is seen from anywhere outside.
    pub fn is_seen(&self, triangle: u32, double_sided: bool) -> bool {
        self.faces(triangle).is_none_or(|(middle, normal)| {
            self.sky(middle, normal) > 0.0 || double_sided && self.sky(middle, -normal) > 0.0
        })
    }

    /// For each triangle of a lining how far behind it the outside lies, and infinity for all others.
    pub fn linings(&self) -> Vec<f32> {
        /// Of the whole. What is thicker has two sides that both count.
        const THICK: f32 = 0.05;
        /// Of what the outside sees, a lining sees less than this.
        const LESS: f32 = 0.6;
        let count = self.mesh.num_triangles() as u32;
        let lining = |triangle: u32| {
            let (middle, normal) = self.faces(triangle)?;
            let ray = Ray::new(middle - normal * self.size * 1e-4, -normal);
            let most = self.size * THICK;
            let hit = (self.mesh).cast_local_ray_and_get_normal(&ray, most, false)?;
            let (outside, faces) = self.faces(hit.subshape)?;
            let is_lining = faces.dot(normal) < -0.3
                && self.sky(middle, normal) < self.sky(outside, faces) * LESS;
            is_lining.then_some(hit.time_of_impact)
        };
        let all = (0..count).into_par_iter();
        all.map(|triangle| lining(triangle).unwrap_or(f32::INFINITY))
            .collect()
    }
}
