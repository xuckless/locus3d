//! A figure of two balls on bones, red below and blue above, of more triangles than it needs far away.

use serde_json::{Value, json};

/// Along the ring, and from pole to pole.
const SIDES: [usize; 2] = [64, 48];
pub const TRIANGLES: usize = SIDES[0] * SIDES[1] * 2;

/// The JSON and the bytes. The bones are at the heights 0, 1, 2 and 3, one above the other. All of the lower ball hangs on
/// the second, all of the upper one on the third with a little of the fourth; the first moves nothing. The lower ball can
/// take a shape, in which its first corner is a metre higher.
pub fn puppet() -> (Value, Vec<u8>) {
    let mut bin: Vec<u8> = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut add = |bytes: Vec<u8>, about: Value| {
        views.push(json!({"buffer": 0, "byteOffset": bin.len(), "byteLength": bytes.len()}));
        bin.extend(bytes);
        let mut about = about;
        about["bufferView"] = (views.len() - 1).into();
        accessors.push(about);
        accessors.len() - 1
    };
    let floats = |all: Vec<f32>| {
        all.iter()
            .flat_map(|one| one.to_le_bytes())
            .collect::<Vec<u8>>()
    };
    let [around, up] = SIDES;
    let corners = (around + 1) * (up + 1);
    let normals: Vec<f32> = (0..corners)
        .flat_map(|at| {
            let (x, y) = (at % (around + 1), at / (around + 1));
            let turn = (x % around) as f32 / around as f32 * std::f32::consts::TAU;
            let height = y as f32 / up as f32 * std::f32::consts::PI;
            [
                height.sin() * turn.cos(),
                -height.cos(),
                -height.sin() * turn.sin(),
            ]
        })
        .collect();
    let row = around + 1;
    let squares = (0..up).flat_map(|y| (0..around).map(move |x| y * row + x));
    let indices: Vec<u8> = squares
        .flat_map(|at| [at, at + 1, at + row, at + 1, at + row + 1, at + row])
        .flat_map(|corner| (corner as u16).to_le_bytes())
        .collect();
    let float =
        |shape: &str, count: usize| json!({"componentType": 5126, "count": count, "type": shape});
    let normal = add(floats(normals.clone()), float("VEC3", corners));
    let index = add(
        indices,
        json!({"componentType": 5123, "count": TRIANGLES * 3, "type": "SCALAR"}),
    );
    let mut ball = |height: f32, bones: [u8; 4], weights: [f32; 4]| {
        let places: Vec<f32> = (normals.iter().enumerate())
            .map(|(at, part)| part * 0.5 + if at % 3 == 1 { height } else { 0.0 })
            .collect();
        let mut about = float("VEC3", corners);
        about["min"] = json!([-0.5, height - 0.5, -0.5]);
        about["max"] = json!([0.5, height + 0.5, 0.5]);
        let place = add(floats(places), about);
        let bones = add(
            bones.repeat(corners),
            json!({"componentType": 5121, "count": corners, "type": "VEC4"}),
        );
        let weights = add(floats(weights.repeat(corners)), float("VEC4", corners));
        json!({"POSITION": place, "NORMAL": normal, "JOINTS_0": bones, "WEIGHTS_0": weights})
    };
    let below = ball(1.0, [1, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]);
    let above = ball(2.0, [2, 3, 0, 0], [0.999, 0.001, 0.0, 0.0]);
    let matrices = (0..4).flat_map(|height| {
        let mut matrix = [0.0; 16];
        for at in [0, 5, 10, 15] {
            matrix[at] = 1.0;
        }
        matrix[13] = -(height as f32);
        matrix
    });
    let matrices = add(floats(matrices.collect()), float("MAT4", 4));
    // One corner, said by its number alone.
    add(vec![0, 0], json!({}));
    add(floats(vec![0.0, 1.0, 0.0]), json!({}));
    accessors.truncate(accessors.len() - 2);
    let [at, by] = [views.len() - 2, views.len() - 1];
    accessors.push(json!({"componentType": 5126, "count": corners, "type": "VEC3", "min": [0, 0, 0], "max": [0, 1, 0], "sparse": {
        "count": 1,
        "indices": {"bufferView": at, "componentType": 5123},
        "values": {"bufferView": by},
    }}));
    let shape = accessors.len() - 1;
    let color = |color: Value| json!({"pbrMetallicRoughness": {"baseColorFactor": color, "metallicFactor": 0}});
    let bone = |name: &str, height: u8, children: Value| json!({"name": name, "translation": [0, height, 0], "children": children});
    let mut nodes = vec![
        json!({"name": "Below", "mesh": 0, "skin": 0}),
        json!({"name": "Above", "mesh": 1, "skin": 0}),
        bone("Root", 0, json!([3])),
        bone("Hips", 1, json!([4])),
        bone("Head", 1, json!([5])),
        bone("Hat", 1, json!([])),
    ];
    nodes[5].as_object_mut().unwrap().remove("children");
    let json = json!({
        "asset": {"version": "2.0"},
        "scenes": [{"nodes": [0, 1, 2]}],
        "nodes": nodes,
        "skins": [{"joints": [2, 3, 4, 5], "inverseBindMatrices": matrices}],
        "materials": [color(json!([1, 0, 0, 1])), color(json!([0, 0, 1, 1]))],
        "meshes": [
            {"primitives": [{"attributes": below, "indices": index, "material": 0, "targets": [{"POSITION": shape}]}]},
            {"primitives": [{"attributes": above, "indices": index, "material": 1}]},
        ],
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": bin.len()}],
    });
    (json, bin)
}
