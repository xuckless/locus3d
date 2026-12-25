//! Pictures for the Screenshot command, taken by a camera made for the one picture, so no camera of the scene moves and
//! the editor's gizmo is not in it.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::image::{Image, ImageFormat};
use bevy::prelude::*;
use bevy::render::camera::TemporalJitter;
use bevy::render::render_resource::{PipelineCache, TextureFormat, TextureUsages};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::window::PrimaryWindow;
use locus_protocol::{CommandError, Id, Reply, Viewpoint};

use crate::cameras::Shutter;
use crate::environment::Rays;
use crate::execute::Answer;
use crate::interface::Interfaced;
use crate::look::Sight;

/// How many shaders the renderer still waits for. The renderer runs in a world of its own and tells it through this.
#[derive(Resource, Clone, Default)]
pub struct ShadersMissing(Arc<AtomicUsize>);

/// The picture, back from the GPU, on the camera that took it.
#[derive(Component)]
struct Developed(Image);

pub struct Picture {
    path: PathBuf,
    pub camera: Entity,
    step: Step,
}

enum Step {
    /// Draws and throws away, until meshes, shadows and shaders are all there.
    Warming {
        frames: u32,
    },
    Waiting,
}

pub fn plugin(app: &mut App) {
    let missing = ShadersMissing::default();
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render
            .insert_resource(missing.clone())
            .add_systems(Render, count_missing.in_set(RenderSystems::Cleanup));
        app.insert_resource(missing);
    }
}

fn count_missing(missing: Res<ShadersMissing>, shaders: Res<PipelineCache>) {
    missing
        .0
        .store(shaders.waiting_pipelines().count(), Ordering::Relaxed);
}

impl ShadersMissing {
    /// Of an engine that can take pictures.
    pub fn of(world: &World) -> Result<&Self, CommandError> {
        (world.get_resource()).ok_or_else(|| {
            CommandError::NoView(
                "the engine runs without a GPU; `look` tells what is in view, and `film` with `views` [] where bones are"
                    .into(),
            )
        })
    }

    /// Whether a camera that has drawn so many frames has to go on before its picture is whole.
    pub fn waits(&self, frames: u32, least: u32) -> bool {
        /// A shader that does not compile would be waited for without end.
        const MOST: u32 = 1200;
        let missing = self.0.load(Ordering::Relaxed);
        if frames >= MOST && missing > 0 {
            warn!("{missing} shaders are still not compiled; the picture may lack something");
        }
        frames < least || (missing > 0 && frames < MOST)
    }
}

/// The renderer needs a few frames for new things, and may run a frame behind.
pub const LEAST: u32 = 4;

/// A picture for a camera to draw into and to copy from.
pub fn canvas(size: UVec2) -> Image {
    let mut image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    // Every frame overwrites all of it.
    image.data = None;
    image.copy_on_resize = false;
    image
}

impl Picture {
    pub fn start(
        world: &mut World,
        path: PathBuf,
        from: Option<Viewpoint>,
        camera: Option<Id>,
    ) -> Result<Self, CommandError> {
        // What the player sees has the game's interface over it.
        let is_whole = from.is_none() && camera.is_none();
        let sight = Sight::new(world, from, camera)?;
        let picture = Self::of(world, path, sight)?;
        if is_whole {
            world.entity_mut(picture.camera).insert(Interfaced);
        }
        Ok(picture)
    }

    pub fn of(world: &mut World, path: PathBuf, sight: Sight) -> Result<Self, CommandError> {
        ShadersMissing::of(world)?;
        let image = world
            .resource_mut::<Assets<Image>>()
            .add(canvas(sight.size.as_uvec2()));
        let mut windows = world.query_filtered::<&Window, With<PrimaryWindow>>();
        // The interface's sizes go by it.
        let scale_factor = windows.single(world).map_or(1.0, Window::scale_factor);
        let target = ImageRenderTarget {
            handle: image,
            scale_factor,
        };
        let mut camera = world.spawn((
            Shutter,
            Camera3d::default(),
            sight.pose,
            RenderTarget::Image(target),
        ));
        // Afterwards, as the `Lens` that comes along with a camera puts one there.
        camera.insert(sight.projection);
        Ok(Self {
            path,
            camera: camera.id(),
            step: Step::Warming { frames: 0 },
        })
    }

    /// Nobody waits for it any more.
    pub fn give_up(&self, world: &mut World) {
        world.despawn(self.camera);
    }

    /// Called once a frame, until it gives the answer.
    pub fn go_on(mut self, world: &mut World) -> Result<Answer, Self> {
        /// What rays bring is noise until as many frames are taken together, and edges that take in the pictures before
        /// have steps.
        const MANY: u32 = 64;
        match &mut self.step {
            Step::Warming { frames } => {
                let camera = world.entity(self.camera);
                let least = match camera.contains::<Rays>() || camera.contains::<TemporalJitter>() {
                    true => MANY,
                    false => LEAST,
                };
                if world.resource::<ShadersMissing>().waits(*frames, least) {
                    *frames += 1;
                    return Err(self);
                }
                let target = world
                    .get::<RenderTarget>(self.camera)
                    .expect("made with one")
                    .clone();
                let camera = self.camera;
                (world.spawn(Screenshot(target))).observe(
                    move |captured: On<ScreenshotCaptured>, mut commands: Commands| {
                        let mut camera = commands.entity(camera);
                        camera.try_insert(Developed(captured.image.clone()));
                    },
                );
                self.step = Step::Waiting;
                Err(self)
            }
            Step::Waiting => {
                let developed = world.entity_mut(self.camera).take();
                let Some(Developed(image)) = developed else {
                    return Err(self);
                };
                world.despawn(self.camera);
                Ok(self.write(image))
            }
        }
    }

    fn write(&self, image: Image) -> Answer {
        let failed =
            |error: String| CommandError::File(format!("{}: {error}", self.path.display()));
        let format = ImageFormat::Png
            .as_image_crate_format()
            .expect("PNG support is compiled in");
        let image = image
            .try_into_dynamic()
            .map_err(|error| failed(error.to_string()))?;
        // Without the alpha channel, which holds leftovers of the drawing.
        (image.to_rgb8().save_with_format(&self.path, format))
            .map_err(|error| failed(error.to_string()))?;
        Ok(Reply::Done)
    }
}
