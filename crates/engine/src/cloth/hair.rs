//! Hair: strands that a model has as lines. A few of them, the guides, are solved as chains, and each strand goes like the three
//! guides that grow nearest to it. From afar the guides alone are drawn, as wide ribbons on the bones.

use bevy::asset::{RenderAssetUsages, embedded_asset};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use locus_soft::gpu::Strand;
use locus_soft::{Link, POINTS, Shape};

use super::cut::{self, Cut, Look};

/// Shows the lines of the entity's mesh as strands of hair that swing, on the node of a `Model` that is the hair: in Blender a
/// Hair Curves object on the head. They keep off the body as a `Cloth` does. The colour is that of the material.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
pub struct Hair {
    /// How firmly it keeps its style, from 0, a rope, to 1, stiff with spray.
    pub stiff: f32,
    /// How far the ends may be from where the style has them, in metres; nearer to the root it is less.
    pub loose: f32,
    /// How thick a strand is at its root, in metres. Few strands have to be thicker than real ones to cover a head.
    pub width: f32,
    /// How much it shines, from 0 to 1.
    pub shine: f32,
}

impl Default for Hair {
    fn default() -> Self {
        Self {
            stiff: 0.5,
            loose: 0.15,
            width: 0.0005,
            shine: 0.5,
        }
    }
}

pub fn check_hair(hair: &mut Hair) -> Result<(), String> {
    let is_right = (0.0..=1.0).contains(&hair.stiff)
        && hair.loose >= 0.0
        && (0.00001..=0.05).contains(&hair.width)
        && (0.0..=1.0).contains(&hair.shine);
    is_right.then_some(()).ok_or(
        "hair is stiff and shines from 0 to 1, loose is 0 or more, and its width from 0.00001 to 0.05 metres".into(),
    )
}

impl Hair {
    /// As that of a `Goal`.
    pub fn pull(&self) -> f32 {
        /// At 1. Upside down it is then 2 cm from its style.
        const FIRM: f32 = 800.0;
        FIRM * self.stiff * self.stiff
    }
}

/// More would take a GPU too long.
const MOST: usize = 60_000;
/// One guide for so many strands, within these.
const FOLLOW: usize = 12;
const FEWEST: usize = 16;
const GUIDES: usize = 600;

pub type HairMaterial = ExtendedMaterial<StandardMaterial, Strands>;

/// The light on it, as in hair.wesl.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct Strands {
    #[uniform(100)]
    shine: f32,
}

const SHADER: &str = "embedded://locus_engine/cloth/hair.wesl";

impl MaterialExtension for Strands {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

pub fn plugin(app: &mut App) {
    embedded_asset!(app, "hair.wesl");
    app.add_plugins(MaterialPlugin::<HairMaterial>::default());
}

pub fn material(of: &StandardMaterial, hair: &Hair) -> HairMaterial {
    HairMaterial {
        base: StandardMaterial {
            base_color: of.base_color,
            perceptual_roughness: 0.8,
            // It has a shine of its own.
            reflectance: 0.0,
            double_sided: true,
            cull_mode: None,
            ..default()
        },
        extension: Strands { shine: hair.shine },
    }
}

/// The lines of a mesh, each from its root on: the end that comes first in the file.
fn lines(mesh: &Mesh, count: usize, of: &[u32]) -> Result<Vec<Vec<u32>>, String> {
    let corners: Vec<u32> = match mesh.indices() {
        Some(indices) => indices.iter().map(|index| of[index]).collect(),
        None => of.to_vec(),
    };
    let sides: Vec<[u32; 2]> = match mesh.primitive_topology() {
        PrimitiveTopology::LineList => corners.as_chunks().0.to_vec(),
        PrimitiveTopology::LineStrip => corners.windows(2).map(|two| [two[0], two[1]]).collect(),
        _ => return Err("its mesh is not made of lines".into()),
    };
    let mut beside: Vec<Vec<u32>> = vec![Vec::new(); count];
    for [a, b] in sides.into_iter().filter(|[a, b]| a != b) {
        beside[a as usize].push(b);
        beside[b as usize].push(a);
    }
    let mut is_done = vec![false; count];
    let mut all = Vec::new();
    for start in 0..count as u32 {
        if beside[start as usize].len() != 1 || is_done[start as usize] {
            continue;
        }
        let mut line = vec![start];
        is_done[start as usize] = true;
        while let Some(next) = (beside[*line.last().expect("it has the first") as usize].iter())
            .find(|next| !is_done[**next as usize])
        {
            is_done[*next as usize] = true;
            line.push(*next);
        }
        all.push(line);
    }
    match all.len() {
        0 => Err("its mesh has no line with two ends".into()),
        many if many > MOST => Err(format!("it has {many} strands, and {MOST} are the most")),
        _ => Ok(all),
    }
}

/// A line as `POINTS` points that are equally far apart.
fn even(line: &[u32], places: &[Vec3]) -> [Vec3; POINTS] {
    let mut far = vec![0.0];
    for two in line.windows(2) {
        let step = places[two[0] as usize].distance(places[two[1] as usize]);
        far.push(far[far.len() - 1] + step);
    }
    let whole = far[far.len() - 1];
    std::array::from_fn(|point| {
        let at = whole * point as f32 / (POINTS - 1) as f32;
        let next = far
            .partition_point(|far| *far < at)
            .clamp(1, line.len() - 1);
        let share = (at - far[next - 1]) / (far[next] - far[next - 1]).max(1e-9);
        let [a, b] = [line[next - 1], line[next]].map(|point| places[point as usize]);
        a.lerp(b, share.min(1.0))
    })
}

/// The strands of a mesh, with the mesh that shows them and the one that does from afar.
pub fn cut(from: &Mesh, hair: &Hair, scale: Vec3) -> Result<(Cut, Mesh, Mesh), String> {
    let (places, of, _, bones) = cut::points(from)?;
    let lines = lines(from, places.len(), &of)?;
    let bones: Vec<cut::Bones> = (lines.iter())
        .map(|line| match &bones {
            Some(bones) => bones[line[0] as usize],
            None => ([0; 4], [1.0, 0.0, 0.0, 0.0]),
        })
        .collect();
    let strands: Vec<[Vec3; POINTS]> = lines.iter().map(|line| even(line, &places)).collect();
    // Those that others follow are spread evenly: each next one is a golden cut of the way on.
    let count = (strands.len() / FOLLOW)
        .clamp(FEWEST, GUIDES)
        .min(strands.len());
    let mut order: Vec<(u32, usize)> = (0..strands.len())
        .map(|strand| ((strand as u32).wrapping_mul(2654435769), strand))
        .collect();
    order.sort_unstable();
    let guides: Vec<usize> = order[..count].iter().map(|(_, strand)| *strand).collect();

    let particles = (guides.iter())
        .flat_map(|guide| strands[*guide].iter().enumerate())
        // The first two say which way it grows.
        .map(|(point, at)| (*at * scale).extend(if point < 2 { 0.0 } else { 1.0 }));
    let particles: Vec<Vec4> = particles.collect();
    let bend = 10f32.powf(-4.0 - 3.0 * hair.stiff);
    let link = |a: usize, b: usize, give: f32| Link {
        ends: [a as u32, b as u32],
        length: particles[a].truncate().distance(particles[b].truncate()),
        give,
    };
    let links: Vec<Link> = (0..count * POINTS)
        .flat_map(|at| {
            let left = POINTS - 1 - at % POINTS;
            let next = (left > 0).then(|| link(at, at + 1, 0.0));
            next.into_iter()
                .chain((left > 1).then(|| link(at, at + 2, bend)))
        })
        .collect();
    let rooms = (0..count * POINTS).map(|at| {
        let along = (at % POINTS).saturating_sub(1) as f32 / (POINTS - 2) as f32;
        hair.loose * along
    });
    let long = |strand: &[Vec3; POINTS]| -> f32 {
        strand
            .windows(2)
            .map(|two| (two[0] * scale).distance(two[1] * scale))
            .sum()
    };
    let reach = strands.iter().map(long).fold(0.0, f32::max);
    let root = |strand: usize| strands[strand][0] * scale;
    let grown = strands
        .iter()
        .zip(&bones)
        .enumerate()
        .map(|(strand, (_, bones))| {
            let mut near = [(0, f32::MAX); 3];
            for (guide, other) in guides.iter().enumerate() {
                let far = root(strand).distance_squared(root(*other));
                if far < near[2].1 {
                    near[2] = (guide as u32, far);
                    near.sort_by(|a, b| a.1.total_cmp(&b.1));
                }
            }
            let shares = near.map(|(_, far)| 1.0 / (far + 1e-8));
            let whole: f32 = shares.iter().sum();
            let near = std::array::from_fn(|at| (near[at].0, shares[at] / whole));
            Strand::new(near, bones.0.map(u32::from), bones.1)
        });
    let grown: Vec<Strand> = grown.collect();
    let shown = ribbons(strands.iter().map(|strand| (strand, 0.0, None)));
    // Together they cover as much.
    let wide = hair.width / scale.x.max(1e-6) * strands.len() as f32 / count as f32;
    let afar = guides
        .iter()
        .map(|guide| (&strands[*guide], wide, Some(bones[*guide])));
    let afar = ribbons(afar);
    let cut = Cut {
        rooms: rooms.collect(),
        reach,
        apart: 0.0,
        places: (guides.iter()).flat_map(|guide| strands[*guide]).collect(),
        bones: Some(
            guides
                .iter()
                .flat_map(|guide| [bones[*guide]; POINTS])
                .collect(),
        ),
        shape: Shape::new(particles, &links, &[], &[])?,
        look: Look::Strands {
            strands: grown,
            points: strands.into_iter().flatten().collect(),
            layout: cut::layout(&shown),
        },
    };
    Ok((cut, shown, afar))
}

type Ribbon<'a> = (&'a [Vec3; POINTS], f32, Option<cut::Bones>);

/// A mesh with a corner to either side of each point, so wide in all, lying flat on the head.
fn ribbons<'a>(all: impl Iterator<Item = Ribbon<'a>> + Clone) -> Mesh {
    let count = all.clone().count();
    let roots = all.clone().map(|(strand, ..)| strand[0]);
    let middle = roots.sum::<Vec3>() / count.max(1) as f32;
    let (mut places, mut normals, mut tangents) = (Vec::new(), Vec::new(), Vec::new());
    let (mut uvs, mut colors, mut bones, mut weights) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (index, (strand, wide, own)) in all.enumerate() {
        // No two are the same, and deep in the hair it is darker.
        let tint = 0.8 + 0.4 * (index as f32 * 0.618_034).fract();
        for point in 0..POINTS {
            let along = strand[(point + 1).min(POINTS - 1)] - strand[point.saturating_sub(1)];
            let along = along.normalize_or(Vec3::Y);
            let out = (strand[point] - middle)
                .reject_from(along)
                .normalize_or(along.any_orthonormal_vector());
            let side = along.cross(out);
            let share = point as f32 / (POINTS - 1) as f32;
            let shade = tint * (0.55 + 0.45 * (share * 4.0).min(1.0));
            for edge in [-0.5, 0.5] {
                places.push(strand[point] + side * wide * edge * (1.0 - 0.6 * share));
                normals.push(out);
                tangents.push(along.extend(1.0));
                uvs.push(vec2(edge + 0.5, share));
                colors.push([shade, shade, shade, 1.0]);
                if let Some((own, own_weights)) = own {
                    bones.push(own);
                    weights.push(own_weights);
                }
            }
        }
    }
    let quads = (0..count * POINTS).filter(|at| at % POINTS < POINTS - 1);
    let indices = quads.flat_map(|at| [0, 1, 2, 2, 1, 3].map(|corner| at as u32 * 2 + corner));
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, places)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tangents)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices.collect()));
    if !bones.is_empty() {
        let bones = bevy::mesh::VertexAttributeValues::Uint16x4(bones);
        mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, bones);
        mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights);
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line of three points and one of two, as an exporter writes them.
    fn tuft(topology: PrimitiveTopology) -> Mesh {
        let places = [
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 3.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 1.1],
        ];
        Mesh::new(topology, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, places.to_vec())
            .with_inserted_indices(Indices::U32(vec![1, 0, 1, 2, 3, 4]))
    }

    #[test]
    fn lines_become_strands_from_their_roots_on() {
        let scale = Vec3::splat(2.0);
        let (cut, near, far) =
            cut(&tuft(PrimitiveTopology::LineList), &Hair::default(), scale).unwrap();
        let Look::Strands { points, .. } = &cut.look else {
            panic!("no strands")
        };
        let step = 1.0 / (POINTS - 1) as f32;
        for point in 0..POINTS {
            let along = point as f32 * step;
            let right = [vec3(0.0, 3.0 * along, 0.0), vec3(1.0, 0.0, 1.1 * along)];
            for (strand, right) in right.into_iter().enumerate() {
                let at = points[strand * POINTS + point];
                assert!(at.distance(right) < 1e-5, "{at}, not {right}");
            }
        }
        assert_eq!(cut.reach, 6.0);
        // As few as these all lead, and two points of each are held.
        assert_eq!(cut.rooms.iter().filter(|room| **room == 0.0).count(), 4);
        for mesh in [near, far] {
            assert_eq!(mesh.count_vertices(), 2 * POINTS * 2);
        }
    }

    #[test]
    fn what_has_no_strands_is_told() {
        let reason = cut(
            &tuft(PrimitiveTopology::TriangleList),
            &Hair::default(),
            Vec3::ONE,
        );
        assert_eq!(reason.err().unwrap(), "its mesh is not made of lines");
    }
}
