//! A model of a person without a mesh, for ragdolls.

use bevy::math::{Quat, Vec3, vec3};
use serde_json::{Value, json};

use crate::model::glb;

/// A person by Rigify's names, 1.7 m high, with hanging arms: the bone above, where a bone begins and which way it goes.
/// Those of the left side are here once.
pub const PERSON: [(&str, &str, [f32; 3], [f32; 3]); 11] = [
    ("DEF-spine", "", [0.0, 0.95, 0.0], [0.0, 1.0, 0.0]),
    (
        "DEF-spine.001",
        "DEF-spine",
        [0.0, 1.05, 0.0],
        [0.0, 1.0, 0.0],
    ),
    (
        "DEF-spine.003",
        "DEF-spine.001",
        [0.0, 1.2, 0.0],
        [0.0, 1.0, 0.0],
    ),
    (
        "DEF-spine.006",
        "DEF-spine.003",
        [0.0, 1.5, 0.0],
        [0.0, 1.0, 0.0],
    ),
    (
        "DEF-upper_arm.L",
        "DEF-spine.003",
        [0.18, 1.4, 0.0],
        [0.15, -1.0, 0.0],
    ),
    (
        "DEF-forearm.L",
        "DEF-upper_arm.L",
        [0.22, 1.13, 0.0],
        [0.1, -1.0, 0.1],
    ),
    (
        "DEF-hand.L",
        "DEF-forearm.L",
        [0.245, 0.88, 0.025],
        [0.0, -1.0, 0.0],
    ),
    (
        "DEF-thigh.L",
        "DEF-spine",
        [0.1, 0.93, 0.0],
        [0.0, -1.0, 0.03],
    ),
    (
        "DEF-shin.L",
        "DEF-thigh.L",
        [0.1, 0.5, 0.013],
        [0.0, -1.0, -0.03],
    ),
    (
        "DEF-foot.L",
        "DEF-shin.L",
        [0.1, 0.08, 0.0],
        [0.0, -0.4, 1.0],
    ),
    (
        "DEF-toe.L",
        "DEF-foot.L",
        [0.1, 0.03, 0.13],
        [0.0, 0.0, 1.0],
    ),
];

/// Each bone with the name of the one above it, where it is and how it is turned in the model; those above come first.
pub fn bones() -> Vec<(String, String, Vec3, Quat)> {
    let mut bones: Vec<(String, String, Vec3, Quat)> = Vec::new();
    for (side, way) in [(".L", 1.0), (".R", -1.0)] {
        for (name, above, at, along) in PERSON {
            let [name, above] = [name, above].map(|name| name.replace(".L", side));
            if bones.iter().all(|bone| bone.0 != name) {
                let mirror = vec3(way, 1.0, 1.0);
                let along = Vec3::from(along).normalize() * mirror;
                let turn = Quat::from_rotation_arc(Vec3::Y, along);
                bones.push((name, above, Vec3::from(at) * mirror, turn));
            }
        }
    }
    bones
}

pub fn nodes(bones: &[(String, String, Vec3, Quat)]) -> Value {
    let nodes = (bones.iter())
        .map(|(name, above, at, turn)| {
            let up = bones.iter().find(|bone| bone.0 == *above);
            let (from, base) = up.map_or((Vec3::ZERO, Quat::IDENTITY), |up| (up.2, up.3));
            let below = |index: &usize| bones[*index].1 == *name;
            let children: Vec<usize> = (0..bones.len()).filter(below).collect();
            json!({
                "name": name,
                "translation": (base.inverse() * (*at - from)).to_array(),
                "rotation": (base.inverse() * *turn).to_array(),
                "children": children,
            })
        })
        .collect();
    Value::Array(nodes)
}

// Not every test takes it without actions.
#[allow(dead_code)]
pub fn person() -> Vec<u8> {
    let bones = bones();
    let joints: Vec<usize> = (0..bones.len()).collect();
    glb(nodes(&bones), json!({"skins": [{"joints": joints}]}))
}
