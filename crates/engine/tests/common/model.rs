//! Makes glTF files as the Blender add-on writes them.

use std::fs;
use std::path::Path;

use serde_json::{Value, json};

/// A .glb with these nodes, all in the scene but those that are another's children, which may show mesh 0, a cube with
/// sides of 2, or mesh 1, a flat square. `more` are further parts of the file.
// Not every test makes one of its own.
#[allow(dead_code)]
pub fn glb(nodes: Value, more: Value) -> Vec<u8> {
    let corners: Vec<[f32; 3]> = (0..8)
        .map(|corner| [1, 2, 4].map(|bit| if corner & bit == 0 { -1.0 } else { 1.0 }))
        .collect();
    let faces: [[u16; 4]; 6] = [
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
    ];
    let mut bin: Vec<u8> = (corners.iter().flatten())
        .flat_map(|number| number.to_le_bytes())
        .collect();
    let indices = (faces.iter()).flat_map(|[a, b, c, d]| [a, b, c, a, c, d]);
    bin.extend(indices.flat_map(|index| index.to_le_bytes()));
    bin.extend([0.0_f32, 1.5].iter().flat_map(|time| time.to_le_bytes()));
    let count = nodes.as_array().unwrap().len();
    let children: Vec<u64> = (nodes.as_array().unwrap().iter())
        .flat_map(|node| node["children"].as_array().into_iter().flatten())
        .map(|child| child.as_u64().unwrap())
        .collect();
    let roots: Vec<u64> = (0..count as u64)
        .filter(|node| !children.contains(node))
        .collect();
    let mut gltf = json!({
        "asset": {"version": "2.0"},
        "scenes": [{"name": "Scene", "nodes": roots}],
        "nodes": nodes,
        "meshes": [
            {"name": "Cube", "primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]},
            {"name": "Square", "primitives": [{"attributes": {"POSITION": 0}, "indices": 2}]},
        ],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3", "min": [-1, -1, -1], "max": [1, 1, 1]},
            {"bufferView": 1, "componentType": 5123, "count": 36, "type": "SCALAR"},
            {"bufferView": 1, "componentType": 5123, "count": 6, "type": "SCALAR"},
            {"bufferView": 2, "componentType": 5126, "count": 2, "type": "SCALAR", "min": [0], "max": [1.5]},
            {"bufferView": 0, "componentType": 5126, "count": 2, "type": "VEC3"},
        ],
        "bufferViews": [
            {"buffer": 0, "byteLength": 96},
            {"buffer": 0, "byteOffset": 96, "byteLength": 72},
            {"buffer": 0, "byteOffset": 168, "byteLength": 8},
        ],
        "buffers": [{"byteLength": bin.len()}],
    });
    let more = more.as_object().unwrap().clone();
    gltf.as_object_mut().unwrap().extend(more);
    pack(&gltf, &bin)
}

/// The two parts of a .glb as one.
pub fn pack(gltf: &Value, bin: &[u8]) -> Vec<u8> {
    let mut text = gltf.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let number = |number: usize| (number as u32).to_le_bytes();
    let parts: [&[u8]; 9] = [
        b"glTF",
        &number(2),
        &number(28 + text.len() + bin.len()),
        &number(text.len()),
        b"JSON",
        &text,
        &number(bin.len()),
        b"BIN\0",
        bin,
    ];
    parts.concat()
}

/// Puts a file into the project whole, as the add-on does.
pub fn put(project: &Path, file: &str, data: &[u8]) {
    let path = project.join("assets").join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let new = project.join("new");
    fs::write(&new, data).unwrap();
    fs::rename(new, path).unwrap();
}
