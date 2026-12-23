//! The drift script as a wasvy mod, written the way wasvy's README shows. `wit/deps` is copied
//! from wasvy_interface 0.0.11 (MIT or Apache-2.0).

wit_bindgen::generate!({ path: "wit", world: "probe:drift/drift-mod", generate_all });

use serde::{Deserialize, Serialize};
use wasvy::ecs::app::{QueryFor, Schedule, System};

/// The JSON shape Bevy's reflection gives a Transform: vectors are arrays.
#[derive(Serialize, Deserialize)]
struct Transform {
    translation: [f32; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
}

struct Mod;

impl Guest for Mod {
    fn setup(app: App) {
        let system = System::new("drift");
        system.add_query(&[QueryFor::Mut(
            "bevy_transform::components::transform::Transform".to_owned(),
        )]);
        app.add_systems(&Schedule::FixedUpdate, &[&system]);
    }

    fn drift(query: Query) {
        while let Some(row) = query.iter() {
            let component = row.component(0);
            let mut t: Transform = serde_json::from_slice(&component.get()).unwrap();
            t.translation[2] += 1.0 / 64.0;
            component.set(&serde_json::to_vec(&t).unwrap());
        }
    }
}

export!(Mod);
