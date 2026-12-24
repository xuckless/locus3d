//! Meshes: tangents worked out ahead, and triangles and corners in the order that the GPU is quickest with. Neither the
//! triangles nor what their corners hold change.

use bevy_mikktspace::{Geometry, TangentSpace, generate_tangents};
use meshopt::{VertexDataAdapter, VertexStream};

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
    let all: Vec<VertexStream> = (streams.iter())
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
    // As long as there are corners, where the crate's own leaves out the unused ones at the end.
    let mut remap = meshopt::optimize_vertex_fetch_remap(&indices, count);
    remap.resize(count, u32::MAX);
    for stream in &mut *streams {
        *stream = stream.moved(count, &remap);
    }
    meshopt::remap_index_buffer(Some(&indices), count, &remap)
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
