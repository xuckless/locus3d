//! Meshes: tangents worked out ahead, and triangles and corners in the order that the GPU is quickest with. Neither the
//! triangles nor what their corners hold change. Beside them, the same with fewer triangles for farther away.

use bevy_mikktspace::{Geometry, TangentSpace, generate_tangents};
use meshopt::{SimplifyOptions, VertexDataAdapter, VertexStream};
use rayon::prelude::*;

use crate::hidden::Form;

/// One thing that is said of each corner, such as its place.
#[derive(Clone)]
pub struct Stream {
    /// Bytes for each corner; a multiple of four, as GPUs want them.
    pub size: usize,
    pub data: Vec<u8>,
}

impl Stream {
    /// With each corner where `remap` says; those that no triangle has go nowhere.
    fn moved(&self, count: usize, remap: &[u32]) -> Self {
        let mut data = vec![0; count * self.size];
        for (corner, to) in self.data.chunks_exact(self.size).zip(remap) {
            if *to != u32::MAX {
                data[*to as usize * self.size..][..self.size].copy_from_slice(corner);
            }
        }
        Self { data, ..*self }
    }
}

/// How much more work for the vertex shader is fair for less that is painted over; meshoptimizer's own advice.
const OVERDRAW: f32 = 1.05;

/// Orders a mesh of `count` corners. `places` says which stream holds them, if they are plain numbers. `painted` meshes keep
/// the order of their triangles: see-through ones show one behind the other.
pub fn order(
    streams: &mut [Stream],
    indices: Option<Vec<u32>>,
    count: usize,
    places: Option<usize>,
    painted: bool,
) -> Vec<u32> {
    /// More than meshoptimizer compares. A face has some for each shape that it can take.
    const MANY: usize = 16;
    let digests = (streams.len() > MANY).then(|| {
        let digest = |corner: usize| {
            let mut digest = blake3::Hasher::new();
            for Stream { size, data } in &*streams {
                digest.update(&data[corner * size..][..*size]);
            }
            *digest.finalize().as_bytes()
        };
        let data = (0..count).into_par_iter().flat_map_iter(digest).collect();
        Stream { size: 32, data }
    });
    let compared = digests.as_ref().map_or(&*streams, std::slice::from_ref);
    let all: Vec<VertexStream> = (compared.iter())
        .map(|Stream { size, data }| {
            let mut stream = VertexStream::new_with_stride::<u8, u8>(data.as_ptr(), *size);
            stream.size = *size;
            stream
        })
        .collect();
    let (count, remap) = meshopt::generate_vertex_remap_multi(count, &all, indices.as_deref());
    let mut indices = meshopt::remap_index_buffer(indices.as_deref(), remap.len(), &remap);
    for stream in &mut *streams {
        *stream = stream.moved(count, &remap);
    }
    if !painted {
        meshopt::optimize_vertex_cache_in_place(&mut indices, count);
        if let Some(Stream { size, data }) = places.map(|places| &streams[places]) {
            let places = VertexDataAdapter::new(data, *size, 0).expect("whole corners");
            meshopt::optimize_overdraw_in_place(&mut indices, &places, OVERDRAW);
        }
    }
    fetch(streams, &indices, count)
}

/// Puts the corners in the order in which the triangles name them, and leaves out those that none does.
fn fetch(streams: &mut [Stream], indices: &[u32], count: usize) -> Vec<u32> {
    // Not the crate's own, which cuts its table off after as many corners as are named, wherever they are.
    let mut places = vec![u32::MAX; count];
    let mut named = 0;
    for corner in indices {
        let place = &mut places[*corner as usize];
        if *place == u32::MAX {
            *place = named;
            named += 1;
        }
    }
    for stream in streams {
        *stream = stream.moved(named as usize, &places);
    }
    indices
        .iter()
        .map(|corner| places[*corner as usize])
        .collect()
}

/// A mesh with fewer triangles.
pub struct Level {
    pub streams: Vec<Stream>,
    pub indices: Vec<u32>,
    /// How far, in the units of the mesh, it is from what it stands for.
    pub error: f32,
}

/// The levels below a mesh that has been put in order, each with a third of the triangles of the one before.
pub fn levels(
    streams: &[Stream],
    indices: &[u32],
    places: usize,
    normals: Option<usize>,
    double_sided: bool,
) -> Vec<Level> {
    const SHARE: usize = 3;
    /// Fewer triangles than this cost no more than having them does.
    const LEAST: usize = 100 * 3;
    let Stream { size, data } = &streams[places];
    let count = data.len() / size;
    let places = VertexDataAdapter::new(data, *size, 0).expect("whole corners");
    let scale = meshopt::simplify_scale(&places);
    let normals: Vec<f32> = normals.map_or_else(Vec::new, |at| {
        bytemuck::pod_collect_to_vec(&streams[at].data)
    });
    let weights: &[f32] = if normals.is_empty() { &[] } else { &[0.5; 3] };
    // One for each corner, as the C code below reads them even where there are none.
    let locks = vec![false; count];
    let mut levels: Vec<Level> = Vec::new();
    let (mut last, mut worst) = (indices.len(), 0.0_f32);
    // Of a surface that has but one side, what lies behind it can't be seen through it.
    let linings = (double_sided && last / SHARE >= LEAST)
        .then(|| {
            let corners = bytemuck::pod_collect_to_vec::<u8, [f32; 3]>(data);
            Form::new(corners.into_iter(), indices)
        })
        .flatten()
        .map(|form| form.linings());
    let fewer = |from: &[u32], most: usize| {
        let mut error = 0.0;
        let few = meshopt::simplify_with_attributes_and_locks(
            from,
            &places,
            &normals,
            weights,
            size_of::<[f32; 3]>(),
            &locks,
            most,
            1.0,
            SimplifyOptions::None,
            Some(&mut error),
        );
        (few, error * scale)
    };
    while last / SHARE >= LEAST {
        let most = last / SHARE / 3 * 3;
        let (mut few, mut error) = fewer(indices, most);
        if let Some(linings) = &linings {
            /// Both sides move, and by more than the error where they are bent.
            const MORE: f32 = 4.0;
            let triangles = indices.as_chunks::<3>().0.iter().zip(linings);
            let left = triangles.filter(|(_, behind)| **behind > error * MORE);
            let left: Vec<u32> = left.flat_map(|(triangle, _)| *triangle).collect();
            if left.len() < indices.len() {
                (few, error) = fewer(&left, most);
            }
        }
        // Borders and seams stay, so some meshes can't be had with much less.
        if few.is_empty() || few.len() * 3 > last * 2 {
            break;
        }
        last = few.len();
        worst = worst.max(error);
        meshopt::optimize_vertex_cache_in_place(&mut few, count);
        let mut streams = streams.to_vec();
        let indices = fetch(&mut streams, &few, count);
        levels.push(Level {
            streams,
            indices,
            error: worst,
        });
    }
    levels
}

struct Surface {
    places: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Option<Vec<u32>>,
    tangents: Vec<[f32; 4]>,
}

impl Surface {
    fn corner(&self, triangle: usize, corner: usize) -> usize {
        let at = triangle * 3 + corner;
        (self.indices.as_ref()).map_or(at, |indices| indices[at] as usize)
    }
}

impl Geometry for Surface {
    fn num_faces(&self) -> usize {
        (self.indices.as_ref()).map_or(self.places.len(), Vec::len) / 3
    }

    fn num_vertices_of_face(&self, _: usize) -> usize {
        3
    }

    fn position(&self, triangle: usize, corner: usize) -> [f32; 3] {
        self.places[self.corner(triangle, corner)]
    }

    fn normal(&self, triangle: usize, corner: usize) -> [f32; 3] {
        self.normals[self.corner(triangle, corner)]
    }

    fn tex_coord(&self, triangle: usize, corner: usize) -> [f32; 2] {
        self.uvs[self.corner(triangle, corner)]
    }

    fn set_tangent(&mut self, tangent: Option<TangentSpace>, triangle: usize, corner: usize) {
        let corner = self.corner(triangle, corner);
        let [x, y, z, w] = tangent.unwrap_or_default().tangent_encoded();
        // glTF's hands are the other way round.
        self.tangents[corner] = [x, y, z, -w];
    }
}

/// The tangents that Bevy would work out while loading, the same to the bit. `None` where it would fail.
pub fn tangents(
    places: &Stream,
    normals: &Stream,
    uvs: &Stream,
    indices: Option<Vec<u32>>,
) -> Option<Stream> {
    let places = bytemuck::pod_collect_to_vec(&places.data);
    let mut surface = Surface {
        tangents: vec![[0.0; 4]; places.len()],
        places,
        normals: bytemuck::pod_collect_to_vec(&normals.data),
        uvs: bytemuck::pod_collect_to_vec(&uvs.data),
        indices,
    };
    generate_tangents(&mut surface).ok()?;
    Some(Stream {
        size: size_of::<[f32; 4]>(),
        data: bytemuck::cast_slice(&surface.tangents).to_vec(),
    })
}
