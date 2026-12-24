//! The GPU's part of cloth: it runs the solver for the ticks of a frame, and then puts what has come out into the meshes.

use std::sync::Arc;

use bevy::prelude::*;
use bevy::render::mesh::allocator::{MeshAllocator, MeshAllocatorSettings};
use bevy::render::render_resource::{
    BufferDescriptor, BufferUsages, ComputePassDescriptor, MapMode, PollType,
};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::{ExtractSchedule, MainWorld, Render, RenderApp, RenderSystems};
use locus_soft::gpu::{Crowd, Draw, Dress, Solver};
use locus_soft::{Around, Goal, Shape, Start, Tick};

use super::cut::Cut;
use super::{Draped, STEPS, Slot, Wardrobe, Went, Worn};
use crate::TICK_HZ;
use crate::mode::Game;

/// A mesh that shows a cloth.
struct Shown {
    slot: usize,
    mesh: AssetId<Mesh>,
    cut: Arc<Cut>,
    /// From where the points are to where the mesh is.
    local: Mat4,
    tears: bool,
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
    /// What the crowd is made of, each with what its mesh needs once it was shown.
    made: Vec<(Slot, Option<Dress>)>,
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
    let mut worn = main.query_filtered::<(&Worn, &GlobalTransform), With<Draped>>();
    let meshes = main.query::<&Mesh3d>();
    let shown = worn.iter(&main).filter_map(|(worn, place)| {
        let mesh = meshes.get_manual(&main, worn.shown).ok()?.id();
        let shift = Mat4::from_translation(worn.shifted);
        Some(Shown {
            slot: worn.slot,
            mesh,
            cut: worn.cut.clone(),
            local: Mat4::from(place.affine().inverse()) * shift,
            tears: worn.cloth.tears > 0.0,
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
    let is_same =
        |((new, old), _): &((&Slot, &(Slot, Option<Dress>)), ())| new.count == old.0.count;
    let same = slots.iter().zip(made.iter()).zip(std::iter::repeat(()));
    if crowd.is_none() || slots.len() != made.len() || !same.clone().all(|both| is_same(&both)) {
        let shapes: Vec<&Shape> = slots.iter().map(|slot| &*slot.shape).collect();
        let kept: Vec<bool> = same.map(|both| is_same(&both)).collect();
        let before = crowd.as_ref().map(|old| (old, &kept[..]));
        *crowd = Some(Crowd::new(device, solver, &mut encoder, &shapes, before));
        // Where the links are has changed too.
        *made = slots.iter().map(|slot| (slot.clone(), None)).collect();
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
    for went in ticks.iter().filter(|went| !went.is_empty()) {
        let mut all: Vec<(&Around, &[Goal])> =
            nowhere.iter().map(|goals| (&asleep, &goals[..])).collect();
        for Went {
            slot,
            around,
            goals,
        } in went
        {
            // Another cloth may have come in its place since.
            if all
                .get(*slot)
                .is_some_and(|(_, own)| own.len() == goals.len())
            {
                all[*slot] = (around, goals);
            }
        }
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
        tears,
    } in shown
    {
        let slices = meshes
            .mesh_vertex_slice(mesh)
            .zip(meshes.mesh_index_slice(mesh));
        let (Some((vertices, indices)), Some((of, dress))) = (slices, made.get_mut(*slot)) else {
            continue;
        };
        let dress = dress.get_or_insert_with(|| {
            crowd.dress(device, *slot, &of.shape, &cut.corners, &cut.triangles)
        });
        crowd.draw(
            device,
            solver,
            &mut pass,
            &Draw {
                thing: *slot,
                dress,
                local: *local,
                share: *share,
                vertices: vertices.buffer,
                first_corner: vertices.range.start,
                layout: cut.layout,
                indices: indices.buffer,
                first_index: indices.range.start,
                tears: *tears,
            },
        );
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
