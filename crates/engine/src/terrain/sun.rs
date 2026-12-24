//! Tells the shader of the ground, when it draws a shadow map of the sun, where the camera is that the map is for: the ground
//! takes its form by the distance to that. Bevy has `lod_view_world_position` for this, but looks the camera up by its
//! entity in the wrong world, and so often gives the place of another (0.20.1, `prepare_view_uniforms`).

use bevy::pbr::LightEntity;
use bevy::prelude::*;
use bevy::render::sync_world::MainEntity;
use bevy::render::view::ExtractedView;
use bevy::render::{Render, RenderApp, RenderSystems};

pub fn plugin(app: &mut App) {
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(Render, tell.in_set(RenderSystems::PrepareViews));
    }
}

/// In place of the light's grading, which nothing reads: no picture is made of a shadow map.
fn tell(
    cameras: Query<(&MainEntity, &ExtractedView), Without<LightEntity>>,
    mut lights: Query<&mut ExtractedView, With<LightEntity>>,
) {
    for mut light in &mut lights {
        let of = light.retained_view_entity.auxiliary_entity;
        let camera = of.and_then(|of| cameras.iter().find(|(camera, _)| **camera == of));
        let Some((_, camera)) = camera else {
            // Those of lamps are for all cameras; for them Bevy's own place is right.
            continue;
        };
        let eye = camera.world_from_view.translation();
        let grading = &mut light.color_grading;
        grading.shadows.saturation = eye.x;
        grading.midtones.saturation = eye.y;
        grading.highlights.saturation = eye.z;
        // No true one is, so the shader knows by it.
        grading.shadows.gamma = -1.0;
    }
}
