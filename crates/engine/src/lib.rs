//! The engine: Bevy's plugins, set up the way every locus3d process runs them.

use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::{Backends, RenderCreation, WgpuSettings};

/// Simulation ticks per second; rendering runs at its own rate.
pub const TICK_HZ: f64 = 60.0;

/// When a frame may be drawn without a shader that is still compiling.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Shaders {
    /// Draw without it: no hitch, objects appear when ready. For play.
    Background,
    /// Wait for it: every frame is complete. For screenshots.
    BeforeDrawing,
}

pub struct EnginePlugin {
    pub shaders: Shaders,
}

impl Plugin for EnginePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(
            DefaultPlugins.set(RenderPlugin {
                render_creation: RenderCreation::Automatic(
                    WgpuSettings {
                        // Vulkan only: one backend to prove everywhere (AGENTS.md, Decisions).
                        backends: Some(Backends::VULKAN),
                        ..default()
                    }
                    .into(),
                ),
                synchronous_pipeline_compilation: self.shaders == Shaders::BeforeDrawing,
                ..default()
            }),
        )
        .insert_resource(Time::<Fixed>::from_hz(TICK_HZ));
    }
}
