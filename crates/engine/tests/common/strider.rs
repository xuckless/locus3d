//! A person with actions made by formula: it stands, walks, starts, stops and turns, and a foot that is down stays where it
//! is, as with one that was captured. Nobody ever looked at it for beauty.

use std::f32::consts::PI;

use bevy::math::{Quat, Vec3, vec3};
use serde_json::{Value, json};

use crate::model::pack;
use crate::person;

/// An action: how long it is, how fast its hips go ahead and how far they are turned to the left at a time, how long two
/// steps take, and for which part of that a foot is in the air.
struct Action {
    name: &'static str,
    seconds: f32,
    speed: fn(f32) -> f32,
    turn: fn(f32) -> f32,
    round: f32,
    swing: f32,
}

pub const WALK: f32 = 1.2;
pub const JOG: f32 = 2.0;

/// From 0 to 1 between two times, softly.
fn between(from: f32, to: f32, time: f32) -> f32 {
    let part = ((time - from) / (to - from)).clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

const ACTIONS: [Action; 9] = [
    Action {
        name: "Idle",
        seconds: 2.0,
        speed: |_| 0.0,
        turn: |_| 0.0,
        round: 1.0,
        swing: 0.4,
    },
    Action {
        name: "Walk",
        seconds: 1.0,
        speed: |_| WALK,
        turn: |_| 0.0,
        round: 1.0,
        swing: 0.4,
    },
    Action {
        name: "Jog",
        seconds: 0.6,
        speed: |_| JOG,
        turn: |_| 0.0,
        round: 0.6,
        swing: 0.5,
    },
    Action {
        name: "Start",
        seconds: 2.0,
        speed: |time| WALK * between(0.3, 0.9, time),
        turn: |_| 0.0,
        round: 1.0,
        swing: 0.4,
    },
    Action {
        name: "Stop",
        seconds: 2.5,
        speed: |time| WALK * (1.0 - between(0.5, 1.1, time)),
        turn: |_| 0.0,
        round: 1.0,
        swing: 0.4,
    },
    Action {
        name: "Faster",
        seconds: 2.5,
        speed: |time| WALK + (JOG - WALK) * between(0.6, 1.3, time),
        turn: |_| 0.0,
        round: 0.7,
        swing: 0.5,
    },
    Action {
        name: "Slower",
        seconds: 2.5,
        speed: |time| JOG - (JOG - WALK) * between(0.6, 1.3, time),
        turn: |_| 0.0,
        round: 0.7,
        swing: 0.5,
    },
    Action {
        name: "About",
        seconds: 3.0,
        speed: |time| WALK * (1.0 - between(0.4, 0.9, time) + between(1.1, 1.7, time)),
        turn: |time| PI * between(0.6, 1.4, time),
        round: 0.7,
        swing: 0.5,
    },
    Action {
        name: "Turn",
        seconds: 1.5,
        speed: |_| 0.0,
        turn: |time| PI / 2.0 * between(0.2, 0.9, time),
        round: 0.6,
        swing: 0.5,
    },
];

/// Those that go round and round.
pub const LOOPS: [&str; 3] = ["Idle", "Walk", "Jog"];

pub fn names() -> Vec<&'static str> {
    ACTIONS.iter().map(|action| action.name).collect()
}

impl Action {
    /// Where the hips are over the ground and how they are turned. Before 0 it stood or walked as it does then.
    fn hips(&self, time: f32) -> (Vec3, Quat) {
        const STEP: f32 = 1.0 / 240.0;
        let turned = |time: f32| Quat::from_rotation_y((self.turn)(time));
        let steps = (time.abs() / STEP).round() as i32;
        let way = (0..steps).map(|step| {
            let time = (step as f32 + 0.5) * STEP * time.signum();
            turned(time) * Vec3::Z * (self.speed)(time) * STEP * time.signum()
        });
        (way.sum(), turned(time))
    }

    /// Where a foot is and how it is turned. It leaves the ground only to get somewhere.
    fn foot(&self, side: f32, time: f32) -> (Vec3, Quat) {
        let offset = if side > 0.0 { 0.0 } else { 0.5 };
        let rounds = time / self.round + offset;
        let (round, part) = (rounds.floor(), rounds.rem_euclid(1.0));
        // Under the hip in the middle of the time that it stands.
        let stands = |round: f32| {
            let middle = (round + self.swing + (1.0 - self.swing) / 2.0 - offset) * self.round;
            let (at, turned) = self.hips(middle);
            (at + turned * vec3(0.1 * side, 0.08, 0.0), turned)
        };
        let ((from, was), (to, is)) = (stands(round - 1.0), stands(round));
        if part >= self.swing || from.distance(to) < 0.01 {
            return (to, is);
        }
        let part = part / self.swing;
        let along = between(0.0, 1.0, part);
        let lift = Vec3::Y * 0.1 * (part * PI).sin();
        (from.lerp(to, along) + lift, was.slerp(is, along))
    }
}

/// How the bones that move are turned below the one above them, and where the hips are.
fn pose(
    action: &Action,
    bones: &[(String, String, Vec3, Quat)],
    time: f32,
) -> Vec<(usize, Quat, Vec3)> {
    let find = |name: &str| bones.iter().position(|bone| bone.0 == name).unwrap();
    let hips = find("DEF-spine");
    let (at, turned) = action.hips(time);
    let at = at + Vec3::Y * 0.85;
    let mut all = vec![(hips, turned * bones[hips].3, at)];
    for (end, side) in [("L", 1.0), ("R", -1.0)] {
        let [thigh, shin, foot] =
            ["thigh", "shin", "foot"].map(|bone| find(&format!("DEF-{bone}.{end}")));
        // All seen from the hips, as if they were not turned.
        let from = bones[thigh].2 - bones[hips].2;
        let (goal, stands) = action.foot(side, time);
        let goal = turned.inverse() * (goal - at) - from;
        let [upper, lower] = [
            bones[shin].2 - bones[thigh].2,
            bones[foot].2 - bones[shin].2,
        ];
        let (long, short) = (upper.length(), lower.length());
        let far = goal.length().min((long + short) * 0.999);
        let ahead = goal.normalize();
        let along = (long * long + far * far - short * short) / (2.0 * far);
        let out = (long * long - along * along).max(0.0).sqrt();
        let knee = ahead * along + Vec3::Z.reject_from_normalized(ahead).normalize() * out;
        let thigh_turn =
            Quat::from_rotation_arc(upper.normalize(), knee.normalize()) * bones[thigh].3;
        let shin_way = (ahead * far - knee).normalize();
        let shin_turn = Quat::from_rotation_arc(lower.normalize(), shin_way) * bones[shin].3;
        let foot_turn = turned.inverse() * stands * bones[foot].3;
        let below =
            |above: Quat, turn: Quat, bone: usize| (bone, above.inverse() * turn, Vec3::ZERO);
        all.push(below(bones[hips].3, thigh_turn, thigh));
        all.push(below(thigh_turn, shin_turn, shin));
        all.push(below(shin_turn, foot_turn, foot));
    }
    all
}

pub fn strider() -> Vec<u8> {
    const FRAMES: f32 = 30.0;
    let bones = person::bones();
    let (mut bin, mut accessors, mut views) = (Vec::new(), Vec::new(), Vec::new());
    let mut accessor = |values: Vec<f32>, wide: usize| {
        let form = ["", "SCALAR", "", "VEC3", "VEC4"][wide];
        let size = values.len() * 4;
        views.push(json!({"buffer": 0, "byteOffset": bin.len(), "byteLength": size}));
        accessors.push(json!({"bufferView": accessors.len(), "componentType": 5126, "count": values.len() / wide, "type": form, "min": &values[..wide], "max": &values[values.len() - wide..]}));
        bin.extend(values.iter().flat_map(|value| value.to_le_bytes()));
        accessors.len() - 1
    };
    let animations: Vec<Value> = (ACTIONS.iter())
        .map(|action| {
            let frames = (action.seconds * FRAMES).round() as usize;
            let times: Vec<f32> = (0..=frames).map(|frame| frame as f32 / FRAMES).collect();
            let poses: Vec<_> = times
                .iter()
                .map(|time| pose(action, &bones, *time))
                .collect();
            let input = accessor(times, 1);
            let mut samplers = Vec::new();
            let mut channels = Vec::new();
            let mut add = |node: usize, path: &str, output: usize| {
                channels.push(
                    json!({"sampler": samplers.len(), "target": {"node": node, "path": path}}),
                );
                samplers.push(json!({"input": input, "output": output}));
            };
            for (index, (bone, ..)) in poses[0].iter().enumerate() {
                let turns = poses.iter().flat_map(|pose| pose[index].1.to_array());
                add(*bone, "rotation", accessor(turns.collect(), 4));
            }
            let places = poses.iter().flat_map(|pose| pose[0].2.to_array());
            add(poses[0][0].0, "translation", accessor(places.collect(), 3));
            json!({"name": action.name, "samplers": samplers, "channels": channels})
        })
        .collect();
    let all: Vec<usize> = (0..bones.len()).collect();
    let gltf = json!({
        "asset": {"version": "2.0"},
        "scenes": [{"nodes": [0]}],
        "nodes": person::nodes(&bones),
        "skins": [{"joints": all}],
        "animations": animations,
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": bin.len()}],
    });
    pack(&gltf, &bin)
}
