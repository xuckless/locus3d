//! The bones of a model: its meshes bend with them, however the engine keeps them.

mod common;
#[path = "common/model.rs"]
mod model;
#[path = "common/puppet.rs"]
mod puppet;

use bevy::camera::primitives::Aabb;
use bevy::math::Vec3A;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use common::Engine;
use locus_engine::bones::{Bones, Skin};
use locus_engine::script::Project;
use serde_json::json;

/// The bones of the puppet in the order of its skin.
const BONES: [&str; 4] = ["Root", "Hips", "Head", "Hat"];

fn engine(project: &std::path::Path) -> Engine {
    let (json, bin) = puppet::puppet();
    model::put(project, "puppet.glb", &model::pack(&json, &bin));
    let mut engine = Engine::with(|app| {
        app.insert_resource(Project(project.into()));
    });
    engine.call(json!({"do": "new_scene"}));
    engine
}

#[test]
fn meshes_and_their_boxes_go_with_the_bones() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = engine(dir.path());
    engine.spawn(json!({"Model": "puppet.glb", "Transform": {"translation": [5, 0, 0]}}));
    let head = engine.named("Head");
    let turned = json!({"translation": [0, 1, 2], "rotation": [0, 0, 1, 0]});
    engine.call(json!({"do": "insert", "id": head, "components": {"Transform": turned}}));
    // Waits for the model.
    engine.call(json!({"do": "cast", "from": [0, 9, 0], "direction": [0, -1, 0]}));
    engine.0.update();
    let world = engine.0.world_mut();
    let mut bones = world.query::<(&Name, &GlobalTransform)>();
    let places = BONES.map(|bone| {
        let found = bones.iter(world).find(|(name, _)| name.as_str() == bone);
        found.unwrap().1.affine()
    });
    let mut parts = world.query::<(&Skin, &SkinnedMesh, &Mesh3d, &Aabb, &GlobalTransform)>();
    let mut middles = Vec::new();
    for (skin, own, mesh, around, place) in parts.iter(world) {
        let bones = world.get::<Bones>(skin.figure).unwrap();
        let binds = world.resource::<Assets<SkinnedMeshInverseBindposes>>();
        let binds = binds.get(&own.inverse_bindposes).unwrap();
        let matrices: Vec<Mat4> = skin.matrices(bones, binds).map(Option::unwrap).collect();
        let right = places.iter().zip(&binds[..]);
        let right: Vec<Mat4> = right.map(|(place, bind)| *place * *bind).collect();
        assert_eq!(matrices, right);
        assert!(world.resource::<Assets<Mesh>>().contains(mesh));
        let middle = place.affine().transform_point3a(around.center);
        middles.push(middle.round());
    }
    middles.sort_by(|a, b| a.z.total_cmp(&b.z));
    // The lower ball is where it was, a metre up, and the upper one is with the head, two up and two ahead: a model
    // looks along +Z and the engine along -Z.
    assert_eq!(
        middles,
        [Vec3A::new(5.0, 2.0, -2.0), Vec3A::new(5.0, 1.0, 0.0)]
    );
}
