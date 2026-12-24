//! Cloth cut from a mesh: which points it has, what holds them together, and what they hang by.

use std::collections::BTreeMap;

use avian3d::prelude::ColliderAabb;
use bevy::asset::RenderAssetUsages;
use bevy::math::Affine3A;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues, VertexFormat};
use bevy::prelude::*;
use locus_soft::gpu::{Corner, Layout, Strand};
use locus_soft::{Goal, Shape, weld};

use super::{Cloth, Held};
use crate::cooked::MASK;

/// More would take a GPU too long.
const MOST: usize = 20_000;

/// The bones that move a point, and how much each does.
pub type Bones = ([u16; 4], [f32; 4]);

/// How the points become a mesh. The layout says where the numbers of a corner are.
pub enum Look {
    Mesh {
        /// Which point each corner is.
        corners: Vec<Corner>,
        triangles: Vec<[u32; 3]>,
        layout: Layout,
    },
    /// The points are only those of the guides.
    Strands {
        strands: Vec<Strand>,
        /// Those of all strands.
        points: Vec<Vec3>,
        layout: Layout,
    },
}

pub struct Cut {
    pub shape: Shape,
    /// How far each point may be from where the model has it. At 0 it is held there.
    pub rooms: Vec<f32>,
    /// How far any point gets from what the cloth hangs by, in metres.
    pub reach: f32,
    /// How far they stay away from each other, or 0.
    pub apart: f32,
    pub look: Look,
    /// The points as the mesh has them.
    pub places: Vec<Vec3>,
    pub bones: Option<Vec<Bones>>,
}

/// The places of a mesh without doubles; which of them each corner is; the first corner of each; and what moves it.
type Points = (Vec<Vec3>, Vec<u32>, Vec<usize>, Option<Vec<Bones>>);

pub fn points(mesh: &Mesh) -> Result<Points, String> {
    let corners = floats::<3>(mesh, Mesh::ATTRIBUTE_POSITION).ok_or("its mesh has no places")?;
    let corners: Vec<Vec3> = corners.into_iter().map(Vec3::from).collect();
    let (places, of) = weld(&corners);
    let mut firsts = vec![None; places.len()];
    for (corner, point) in of.iter().enumerate().rev() {
        firsts[*point as usize] = Some(corner);
    }
    let firsts: Vec<usize> = firsts.into_iter().flatten().collect();
    let bones = mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX);
    let bones = bones.zip(floats::<4>(mesh, Mesh::ATTRIBUTE_JOINT_WEIGHT));
    let bones = bones.and_then(|(bones, weights)| match bones {
        VertexAttributeValues::Uint16x4(bones) => {
            let each = firsts
                .iter()
                .map(|corner| (bones[*corner], weights[*corner]));
            Some(each.collect())
        }
        _ => None,
    });
    Ok((places, of, firsts, bones))
}

impl Cut {
    /// With the mesh that shows it. `scale` is that of the mesh in the world. The mesh of a form is first made finer.
    pub fn new(
        from: &Mesh,
        cloth: &Cloth,
        scale: Vec3,
        is_form: bool,
    ) -> Result<(Self, Mesh), String> {
        let mut mesh = from.clone();
        if from.primitive_topology() != PrimitiveTopology::TriangleList {
            return Err("its mesh is not made of triangles".into());
        }
        if is_form {
            mesh = finer(&mesh, cloth.fine, scale)?;
        }
        let (places, of, firsts, bones) = points(&mesh)?;
        let triangles = triangles(&mesh, of.len());
        if places.len() > MOST {
            let count = places.len();
            return Err(format!("it has {count} points, and {MOST} are the most"));
        }
        let sized: Vec<Vec3> = places.iter().map(|place| *place * scale).collect();
        let mask = floats::<1>(&mesh, MASK).filter(|_| cloth.held == Held::Mask);
        let mask = mask.filter(|mask| mask.iter().any(|[held]| *held > 0.99));
        let rooms: Vec<f32> = match mask {
            Some(mask) => (firsts.iter())
                .map(|corner| match mask[*corner][0] {
                    held if held > 0.99 => 0.0,
                    held if held < 0.01 || cloth.loose == 0.0 => Goal::NONE.room,
                    held => (1.0 - held) * cloth.loose,
                })
                .collect(),
            None => (edge(&sized, cloth.held == Held::Corners).into_iter())
                .map(|is_held| if is_held { 0.0 } else { Goal::NONE.room })
                .collect(),
        };

        let points: Vec<[u32; 3]> = (triangles.iter())
            .map(|triangle| triangle.map(|corner| of[corner as usize]))
            .filter(|[a, b, c]| a != b && b != c && c != a)
            .collect();
        let mut masses = vec![0.0; places.len()];
        for triangle in &points {
            let [a, b, c] = triangle.map(|point| sized[point as usize]);
            let mass = (b - a).cross(c - a).length() / 2.0 * cloth.weight;
            for point in triangle {
                masses[*point as usize] += mass / 3.0;
            }
        }
        // What is in no triangle has no weight, and goes where the model has it.
        let light: Vec<f32> = (masses.iter().zip(&rooms))
            .map(|(mass, room)| {
                if *room == 0.0 || *mass <= 0.0 {
                    0.0
                } else {
                    1.0 / mass
                }
            })
            .collect();
        // In metres a newton: silk folds by its own weight, leather hardly.
        let bends = 10f32.powf(-4.0 * cloth.stiff);
        let shape = Shape::cloth(&sized, &light, &points, [0.0, bends])?;
        let rooms: Vec<f32> = (rooms.iter().zip(&light))
            .map(|(room, light)| if *light == 0.0 { 0.0 } else { *room })
            .collect();
        let held = || rooms.iter().zip(&sized).filter(|(room, _)| **room == 0.0);
        let reach = sized.iter().map(|place| {
            let far = held().map(|(_, held)| held.distance_squared(*place));
            far.fold(f32::MAX, f32::min).sqrt()
        });
        let sides = shape.links.all.iter().filter(|link| link.give == 0.0);
        let (sum, count) = sides.fold((0.0, 0), |(sum, count), link| {
            (sum + link.length, count + 1)
        });
        let fine = sum / count.max(1) as f32;
        let corners = dressed(&mesh, &places, &of, &triangles);

        for attribute in [
            Mesh::ATTRIBUTE_JOINT_INDEX,
            Mesh::ATTRIBUTE_JOINT_WEIGHT,
            MASK,
        ] {
            mesh.remove_attribute(attribute);
        }
        if mesh.attribute(Mesh::ATTRIBUTE_NORMAL).is_none() {
            let up = vec![[0.0, 1.0, 0.0]; of.len()];
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, up);
        }
        mesh.insert_indices(Indices::U32(triangles.as_flattened().to_vec()));
        mesh.asset_usage = RenderAssetUsages::RENDER_WORLD;
        let cut = Self {
            reach: reach.fold(0.0, f32::max) * 1.1,
            apart: if cloth.folds {
                fine.min(2.0 * cloth.thick.max(0.005))
            } else {
                0.0
            },
            shape,
            rooms,
            look: Look::Mesh {
                corners,
                triangles,
                layout: layout(&mesh),
            },
            places,
            bones,
        };
        Ok((cut, mesh))
    }

    /// A box around the points that it hangs by, as far out as any other can get.
    pub fn around(&self, goals: &[Vec3]) -> ColliderAabb {
        let held = goals
            .iter()
            .zip(&self.rooms)
            .filter(|(_, room)| **room == 0.0);
        let held = held.map(|(goal, _)| *goal);
        let low = held.clone().fold(Vec3::INFINITY, Vec3::min);
        let high = held.fold(Vec3::NEG_INFINITY, Vec3::max);
        ColliderAabb::from_min_max(low - self.reach, high + self.reach)
    }

    /// Where the model has the points now.
    pub fn goals(&self, matrices: &[Affine3A]) -> Vec<Vec3> {
        let Some(bones) = &self.bones else {
            let all = self.places.iter();
            return all
                .map(|place| matrices[0].transform_point3(*place))
                .collect();
        };
        let moved = |(place, (bones, weights)): (&Vec3, &Bones)| {
            let each = bones
                .iter()
                .zip(weights)
                .filter(|(_, weight)| **weight > 0.0);
            let bone = |bone: &u16| matrices.get(*bone as usize).copied().unwrap_or_default();
            each.map(|(at, weight)| bone(at).transform_point3(*place) * *weight)
                .sum()
        };
        self.places.iter().zip(bones).map(moved).collect()
    }
}

pub fn floats<const N: usize>(
    mesh: &Mesh,
    of: bevy::mesh::MeshVertexAttribute,
) -> Option<Vec<[f32; N]>> {
    let values = mesh.attribute(of)?;
    let is_right = matches!(
        (VertexFormat::from(values), N),
        (VertexFormat::Float32, 1) | (VertexFormat::Float32x3, 3) | (VertexFormat::Float32x4, 4)
    );
    is_right.then(|| {
        let numbers = values.get_bytes().chunks_exact(4 * N);
        numbers.map(bytemuck::pod_read_unaligned).collect()
    })
}

/// The attributes lie one after the other, in the mesh's own order.
pub fn layout(mesh: &Mesh) -> Layout {
    let mut layout = Layout {
        stride: 0,
        place: u32::MAX,
        normal: u32::MAX,
        tangent: u32::MAX,
    };
    for (attribute, _) in mesh.attributes() {
        let own = [
            (Mesh::ATTRIBUTE_POSITION, &mut layout.place),
            (Mesh::ATTRIBUTE_NORMAL, &mut layout.normal),
            (Mesh::ATTRIBUTE_TANGENT, &mut layout.tangent),
        ];
        for (_, at) in own.into_iter().filter(|(one, _)| one.id == attribute.id) {
            *at = layout.stride;
        }
        layout.stride += attribute.format.size() as u32 / 4;
    }
    layout
}

fn triangles(mesh: &Mesh, corners: usize) -> Vec<[u32; 3]> {
    let all: Vec<u32> = match mesh.indices() {
        Some(indices) => indices.iter().map(|index| index as u32).collect(),
        None => (0..corners as u32).collect(),
    };
    all.as_chunks().0.to_vec()
}

/// Which points are at the upper edge or, of a cloth that lies flat, at the one toward -Z; or only the two ends of that.
fn edge(places: &[Vec3], only_ends: bool) -> Vec<bool> {
    let low = places.iter().copied().fold(Vec3::INFINITY, Vec3::min);
    let high = places.iter().copied().fold(Vec3::NEG_INFINITY, Vec3::max);
    let size = high - low;
    let is_flat = size.y < 0.1 * size.z;
    let far = |place: &Vec3| match is_flat {
        true => place.z - low.z,
        false => high.y - place.y,
    };
    let near = 0.01 * size.max_element();
    let along = if size.x >= size.z || is_flat {
        Vec3::X
    } else {
        Vec3::Z
    };
    let is_end = |place: &Vec3| {
        let at = (*place - low).dot(along);
        at <= near || at >= size.dot(along) - near
    };
    let is_held = |place: &Vec3| far(place) <= near && (!only_ends || is_end(place));
    places.iter().map(is_held).collect()
}

/// Which point each corner is, and how its tangent lies between two points beside it.
fn dressed(mesh: &Mesh, places: &[Vec3], of: &[u32], triangles: &[[u32; 3]]) -> Vec<Corner> {
    let tangents = floats::<4>(mesh, Mesh::ATTRIBUTE_TANGENT);
    let mut all: Vec<Corner> = (of.iter()).map(|particle| Corner::new(*particle)).collect();
    let Some(tangents) = tangents else {
        return all;
    };
    for [a, b, c] in triangles.iter().copied() {
        for (own, next, last) in [(a, b, c), (b, c, a), (c, a, b)] {
            let [x, y, z, hand] = tangents[own as usize];
            let [at, next, last] = [own, next, last].map(|corner| of[corner as usize]);
            let place = |point: u32| places[point as usize];
            let (u, v) = (place(next) - place(at), place(last) - place(at));
            // The nearest that these two can make of it.
            let (uu, uv, vv) = (u.dot(u), u.dot(v), v.dot(v));
            let (tu, tv) = (vec3(x, y, z).dot(u), vec3(x, y, z).dot(v));
            let whole = uu * vv - uv * uv;
            if whole > 1e-12 * uu * vv {
                let along = vec2(tu * vv - tv * uv, tv * uu - tu * uv) / whole;
                let corner = &mut all[own as usize];
                (corner.sides, corner.along) = (uvec2(next, last), along);
                corner.hand = hand;
            }
        }
    }
    all
}

/// The same mesh with triangles whose shorter sides are no longer than `fine` metres.
fn finer(mesh: &Mesh, fine: f32, scale: Vec3) -> Result<Mesh, String> {
    let places = floats::<3>(mesh, Mesh::ATTRIBUTE_POSITION).ok_or("its mesh has no places")?;
    let old = triangles(mesh, places.len());
    let side = |triangle: &[u32; 3]| {
        let [a, b, c] = triangle.map(|corner| Vec3::from(places[corner as usize]) * scale);
        let mut sides = [a.distance(b), b.distance(c), c.distance(a)];
        sides.sort_unstable_by(f32::total_cmp);
        sides[1]
    };
    let longest = old.iter().map(side).fold(0.0, f32::max);
    let parts = (longest / fine).ceil().max(1.0) as u32;
    let count = old.len() * ((parts + 1) * (parts + 2) / 2) as usize;
    if count > 4 * MOST {
        return Err(format!(
            "with a point every {fine} m it has {count}, and {MOST} are the most"
        ));
    }
    // Each new corner is so much of the three old ones.
    let mut mixed: Vec<[(u32, f64); 3]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for triangle in &old {
        let mut at = BTreeMap::new();
        for i in 0..=parts {
            for j in 0..=parts - i {
                at.insert((i, j), mixed.len() as u32);
                let shares = [parts - i - j, i, j].map(|share| f64::from(share) / f64::from(parts));
                mixed.push(std::array::from_fn(|corner| {
                    (triangle[corner], shares[corner])
                }));
            }
        }
        for i in 0..parts {
            for j in 0..parts - i {
                indices.extend([at[&(i, j)], at[&(i + 1, j)], at[&(i, j + 1)]]);
                if i + j + 1 < parts {
                    indices.extend([at[&(i + 1, j)], at[&(i + 1, j + 1)], at[&(i, j + 1)]]);
                }
            }
        }
    }
    fn mix<const N: usize>(old: &[[f32; N]], mixed: &[[(u32, f64); 3]]) -> Vec<[f32; N]> {
        let one = |three: &[(u32, f64); 3]| {
            std::array::from_fn(|number| {
                let each = three
                    .iter()
                    .map(|(corner, share)| f64::from(old[*corner as usize][number]) * share);
                each.sum::<f64>() as f32
            })
        };
        mixed.iter().map(one).collect()
    }
    let mut new = Mesh::new(PrimitiveTopology::TriangleList, mesh.asset_usage);
    for (attribute, values) in mesh.attributes() {
        let values: VertexAttributeValues = match values {
            VertexAttributeValues::Float32x2(old) => mix(old, &mixed).into(),
            VertexAttributeValues::Float32x3(old) => mix(old, &mixed).into(),
            VertexAttributeValues::Float32x4(old) => mix(old, &mixed).into(),
            _ => continue,
        };
        new.insert_attribute(*attribute, values);
    }
    new.insert_indices(Indices::U32(indices));
    Ok(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corners(cut: &Cut) -> &[Corner] {
        match &cut.look {
            Look::Mesh { corners, .. } => corners,
            Look::Strands { .. } => &[],
        }
    }

    /// How many points a flag of a metre by half a metre has, and how many of them hold it.
    #[test]
    fn a_plane_becomes_a_flag() {
        let plane = Mesh::from(Plane3d::new(Vec3::Y, vec2(0.5, 0.25)));
        let rows = [
            (Held::Edge, 0.1, [121, 11]),
            (Held::Corners, 0.1, [121, 2]),
            // Without a mask.
            (Held::Mask, 0.6, [9, 3]),
        ];
        for (held, fine, right) in rows {
            let cloth = Cloth {
                held,
                fine,
                ..default()
            };
            // In the world it is half as deep.
            let scale = vec3(1.0, 1.0, 0.5);
            let (cut, mesh) = Cut::new(&plane, &cloth, scale, true).unwrap();
            let holds = cut.rooms.iter().filter(|room| **room == 0.0).count();
            assert_eq!([cut.places.len(), holds], right, "{held:?}, {fine}");
            assert_eq!(corners(&cut).len(), mesh.count_vertices());
            assert!((0.2..0.7).contains(&cut.reach), "{}", cut.reach);
            let mass: f32 = (cut.shape.particles.iter())
                .filter(|one| one.w > 0.0)
                .map(|one| 1.0 / one.w)
                .sum();
            assert!(mass < 0.25 * cloth.weight, "{mass}");
        }
    }

    #[test]
    fn a_mask_says_how_far_each_point_may_go() {
        let triangle = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let mesh = |mask: Vec<f32>| {
            Mesh::new(PrimitiveTopology::TriangleList, default())
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, triangle.to_vec())
                .with_inserted_attribute(MASK, mask)
        };
        let free = Goal::NONE.room;
        let rows = [
            (vec![1.0, 0.5, 0.0], 0.4, Ok(vec![0.0, 0.2, free])),
            (vec![1.0, 0.5, 0.0], 0.0, Ok(vec![0.0, free, free])),
            // One that holds nothing is none.
            (vec![0.0, 0.5, 0.0], 0.4, Ok(vec![free, free, 0.0])),
        ];
        for (mask, loose, right) in rows {
            let cloth = Cloth { loose, ..default() };
            let cut = Cut::new(&mesh(mask.clone()), &cloth, Vec3::ONE, false);
            assert_eq!(cut.map(|(cut, _)| cut.rooms), right, "{mask:?}, {loose}");
        }
    }

    #[test]
    fn a_tangent_is_found_again_from_the_points_beside_it() {
        let plane = Mesh::from(Plane3d::new(Vec3::Y, vec2(0.5, 0.5)));
        let plane = plane.with_generated_tangents().unwrap();
        let tangents = floats::<4>(&plane, Mesh::ATTRIBUTE_TANGENT).unwrap();
        let (cut, _) = Cut::new(&plane, &Cloth::default(), Vec3::ONE, true).unwrap();
        let place = |point: u32| cut.places[point as usize];
        for corner in corners(&cut) {
            let ways = corner
                .sides
                .to_array()
                .map(|side| place(side) - place(corner.particle));
            let made = ways[0] * corner.along.x + ways[1] * corner.along.y;
            let right = Vec4::from(tangents[0]).truncate();
            assert!(made.distance(right) < 1e-3, "{made}, not {right}");
        }
    }
}
