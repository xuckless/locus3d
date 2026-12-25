//! The GPU's part of cloth and hair: it runs the solver for the ticks of a frame, and then puts what has come out into the meshes.

use std::sync::Arc;

use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use bevy::prelude::*;
use bevy::render::mesh::allocator::{MeshAllocator, MeshAllocatorSettings};
use bevy::render::render_resource::{
    BufferDescriptor, BufferUsages, ComputePassDescriptor, MapMode, PollType,
};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::{ExtractSchedule, MainWorld, Render, RenderApp, RenderSystems};
use locus_soft::gpu::{Crowd, Draw, DrawStrands, Dress, Solver, Tress};
use locus_soft::{Around, Goal, Shape, Start, Tick};

use super::cut::{Cut, Look};
use super::{Kind, STEPS, Seen, Slot, Wardrobe, Went, Worn};
use crate::TICK_HZ;
use crate::mode::Game;

/// A mesh that shows a cloth or hair.
struct Shown {
    slot: usize,
    mesh: AssetId<Mesh>,
    cut: Arc<Cut>,
    /// From where the points are to where the mesh is.
    local: Mat4,
    how: How,
}

enum How {
    Cloth {
        tears: bool,
    },
    Hair {
        width: f32,
        /// As the mesh sees them.
        bones: Vec<Mat4>,
        eye: Vec3,
        /// How wide one is a metre away.
        pixel: f32,
        /// Whether it was in a tick yet.
        is_free: bool,
    },
}

/// What came from the game for this frame.
#[derive(Resource, Default)]
struct News {
    slots: Vec<Slot>,
    ticks: Vec<Vec<Went>>,
    shown: Vec<Shown>,
    share: f32,
}

/// All cloths as the GPU has them.
#[derive(Resource, Default)]
struct Loom {
    solver: Option<Solver>,
    crowd: Option<Crowd>,
    /// What the crowd is made of.
    made: Vec<Made>,
}

struct Made {
    slot: Slot,
    /// Of the last tick that it was awake in since the crowd was made. Empty before that.
    goals: Vec<Goal>,
    /// What its mesh needs, once it was shown.
    worn: Option<Looks>,
}

enum Looks {
    Mesh(Dress),
    Strands(Tress),
}

pub fn plugin(app: &mut App) {
    let render = app.sub_app_mut(RenderApp);
    // The solver writes into the meshes.
    (render.world_mut())
        .get_resource_or_init::<MeshAllocatorSettings>()
        .extra_buffer_usages |= BufferUsages::STORAGE;
    render
        .init_resource::<News>()
        .init_resource::<Loom>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(Render, weave.in_set(RenderSystems::PrepareBindGroups));
}

fn extract(mut main: ResMut<MainWorld>, mut news: ResMut<News>) {
    let mut wardrobe = main.resource_mut::<Wardrobe>();
    news.ticks.append(&mut wardrobe.ticks);
    news.slots.clone_from(&wardrobe.slots);
    news.share = match main.resource::<Game>() {
        Game::Playing(_) => main.resource::<Time<Fixed>>().overstep_fraction(),
        // All stands as the last tick left it.
        _ => 1.0,
    };
    let mut worn = main.query::<(Entity, &Worn, &GlobalTransform)>();
    let meshes = main.query::<&Mesh3d>();
    let mut cameras =
        main.query_filtered::<(&Camera, &Projection, &GlobalTransform), With<Camera3d>>();
    let cameras = cameras.iter(&main).filter(|(camera, ..)| camera.is_active);
    let eyes: Vec<(Vec3, f32)> = cameras
        .filter_map(|(camera, projection, place)| {
            let lens = projection.get_clip_from_view();
            let wide = lens.y_axis.y * camera.physical_target_size()?.y as f32;
            let pixel = 2.0 / wide.max(1e-6);
            /// Without perspective all is seen as from very far.
            const AFAR: f32 = 1000.0;
            Some(match lens.w_axis.w == 1.0 {
                true => (place.translation() + place.back() * AFAR, pixel / AFAR),
                false => (place.translation(), pixel),
            })
        })
        .collect();
    let binds = main.resource::<Assets<SkinnedMeshInverseBindposes>>();
    let all = worn
        .iter(&main)
        .filter(|(_, worn, _)| worn.seen == Seen::Free);
    let shown = all.filter_map(|(part, worn, place)| {
        let mesh = meshes.get_manual(&main, worn.shown).ok()?.id();
        let inverse = Mat4::from(place.affine().inverse());
        let how = match &worn.kind {
            Kind::Cloth(cloth) => How::Cloth {
                tears: cloth.tears > 0.0,
            },
            Kind::Hair(hair) => {
                // A strand can only face one of them.
                let far = |(eye, _): &(Vec3, f32)| eye.distance_squared(place.translation());
                let near = eyes.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
                let (eye, pixel) = near
                    .copied()
                    .unwrap_or((place.translation() + Vec3::Z, 0.0));
                let bones = super::matrices(&main, binds, part).into_iter();
                How::Hair {
                    width: hair.width,
                    bones: bones.map(|bone| inverse * Mat4::from(bone)).collect(),
                    eye: inverse.transform_point3(eye),
                    pixel,
                    is_free: worn.last.is_some(),
                }
            }
        };
        Some(Shown {
            slot: worn.slot,
            mesh,
            cut: worn.cut.clone(),
            local: inverse * Mat4::from_translation(worn.shifted),
            how,
        })
    });
    news.shown = shown.collect();
}

fn weave(
    mut news: ResMut<News>,
    mut loom: ResMut<Loom>,
    meshes: Res<MeshAllocator>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let News {
        slots,
        ticks,
        shown,
        share,
    } = &mut *news;
    let ticks = std::mem::take(ticks);
    if slots.is_empty() {
        (loom.crowd, loom.made) = default();
        return;
    }
    let device = device.wgpu_device();
    let Loom {
        solver,
        crowd,
        made,
    } = &mut *loom;
    let solver = solver.get_or_insert_with(|| Solver::new(device));
    let mut encoder = device.create_command_encoder(&default());
    let kept: Vec<bool> = (slots.iter().zip(made.iter()))
        .map(|(new, old)| new.count == old.slot.count)
        .collect();
    if crowd.is_none() || slots.len() != made.len() || kept.contains(&false) {
        let shapes: Vec<&Shape> = slots.iter().map(|slot| &*slot.shape).collect();
        let before = crowd.as_ref().map(|old| (old, &kept[..]));
        *crowd = Some(Crowd::new(device, solver, &mut encoder, &shapes, before));
        // Where the links are has changed too.
        let new = slots.iter().map(|slot| Made {
            slot: slot.clone(),
            goals: Vec::new(),
            worn: None,
        });
        *made = new.collect();
    }
    let crowd = crowd.as_ref().expect("just made");

    let tick = Tick {
        seconds: 1.0 / TICK_HZ as f32,
        steps: STEPS,
    };
    let asleep = Around {
        start: Start::Asleep,
        ..default()
    };
    let nowhere: Vec<Vec<Goal>> = (slots.iter())
        .map(|slot| vec![Goal::NONE; slot.shape.particles.len()])
        .collect();
    for went in ticks.into_iter().filter(|went| !went.is_empty()) {
        let mut around = vec![&asleep; made.len()];
        for own in &went {
            // Another one may have come in its place since.
            let is_it = |made: &&mut Made| made.slot.shape.particles.len() == own.goals.len();
            if let Some(made) = made.get_mut(own.slot).filter(is_it) {
                made.goals.clone_from(&own.goals);
                around[own.slot] = &own.around;
            }
        }
        // One that sleeps keeps its goals, as strands are drawn by how far they are from them.
        let goals = made
            .iter()
            .zip(&nowhere)
            .map(|(made, nowhere)| match made.goals.is_empty() {
                true => &nowhere[..],
                false => &made.goals[..],
            });
        let all: Vec<(&Around, &[Goal])> = around.into_iter().zip(goals).collect();
        crowd.tick(device, solver, &mut encoder, &tick, &all);
    }

    let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
        label: Some("cloth"),
        timestamp_writes: None,
    });
    for Shown {
        slot,
        mesh,
        cut,
        local,
        how,
    } in shown
    {
        let (Some(vertices), Some(made)) = (meshes.mesh_vertex_slice(mesh), made.get_mut(*slot))
        else {
            continue;
        };
        let worn = made.worn.get_or_insert_with(|| match &cut.look {
            Look::Mesh {
                corners, triangles, ..
            } => Looks::Mesh(crowd.dress(device, *slot, &made.slot.shape, corners, triangles)),
            Look::Strands {
                strands, points, ..
            } => Looks::Strands(Tress::new(device, strands, points)),
        });
        match (&cut.look, worn, how) {
            (Look::Mesh { layout, .. }, Looks::Mesh(dress), How::Cloth { tears }) => {
                let Some(indices) = meshes.mesh_index_slice(mesh) else {
                    continue;
                };
                let draw = Draw {
                    thing: *slot,
                    dress,
                    local: *local,
                    share: *share,
                    vertices: vertices.buffer,
                    first_corner: vertices.range.start,
                    layout: *layout,
                    indices: indices.buffer,
                    first_index: indices.range.start,
                    tears: *tears,
                };
                crowd.draw(device, solver, &mut pass, &draw);
            }
            (
                Look::Strands { layout, .. },
                Looks::Strands(tress),
                How::Hair {
                    width,
                    bones,
                    eye,
                    pixel,
                    is_free,
                },
            ) => {
                let draw = DrawStrands {
                    thing: *slot,
                    tress,
                    local: *local,
                    bones,
                    share: (*is_free && !made.goals.is_empty()).then_some(*share),
                    eye: *eye,
                    pixel: *pixel,
                    width: *width,
                    vertices: vertices.buffer,
                    first_corner: vertices.range.start,
                    layout: *layout,
                };
                crowd.draw_strands(device, solver, &mut pass, &draw);
            }
            // Another one came in its place in this frame.
            _ => {}
        }
    }
    drop(pass);
    queue.submit([encoder.finish()]);
}

/// Where the points of an entity's cloth are, as the GPU has them after the frames so far. It waits for the GPU, so it is for
/// tests and tools, and not for games.
pub fn places(app: &mut App, entity: Entity) -> Vec<Vec3> {
    let world = app.world();
    let parts = super::parts(world, entity).into_iter();
    let slots = parts.filter_map(|(part, _)| Some(world.get::<Worn>(part)?.slot));
    let slots: Vec<usize> = slots.collect();
    let render = app.sub_app(RenderApp).world();
    let Some(crowd) = &render.resource::<Loom>().crowd else {
        return Vec::new();
    };
    let device = render.resource::<RenderDevice>().wgpu_device();
    let read = |slot: usize| {
        let (places, range) = crowd.places(slot);
        let size = range.end - range.start;
        let copy = device.create_buffer(&BufferDescriptor {
            label: Some("cloth copy"),
            size,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&default());
        encoder.copy_buffer_to_buffer(places, range.start, &copy, 0, size);
        render.resource::<RenderQueue>().submit([encoder.finish()]);
        copy.slice(..)
            .map_async(MapMode::Read, |done| done.expect("it can be read"));
        (device.poll(PollType::wait_indefinitely())).expect("the GPU gets done");
        let bytes = copy.slice(..).get_mapped_range().expect("it is there");
        let places: Vec<Vec4> = bytemuck::pod_collect_to_vec(&bytes);
        places.into_iter().map(Vec4::truncate).collect::<Vec<_>>()
    };
    slots.into_iter().flat_map(read).collect()
}
