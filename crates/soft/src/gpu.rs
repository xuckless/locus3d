//! The solver on the GPU. What is asked of it here takes place when the encoder is submitted.

use std::mem::size_of;
use std::num::NonZeroU64;

use bytemuck::{Pod, Zeroable, bytes_of, cast_slice};
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BindingType, Buffer, BufferBinding, BufferBindingType, BufferDescriptor,
    BufferUsages, CommandEncoder, ComputePass, ComputePassDescriptor, ComputePipeline,
    ComputePipelineDescriptor, Device, PipelineLayoutDescriptor, ShaderStages, include_wgsl,
};

use crate::{Capsule, Goal, Groups, Shape, Step, Tick};

/// How many capsules a tick can have, and how many steps.
pub const CAPSULES: usize = 64;
pub const STEPS: u32 = 64;

/// As many particles, links or cells a dispatch takes together, as the shader has it.
const TOGETHER: u32 = 64;
/// How far apart the steps are in their buffer: no GPU asks for more.
const STRIDE: usize = 256;

/// The programs, made once for all that is soft.
pub struct Solver {
    own: BindGroupLayout,
    group: BindGroupLayout,
    begin: ComputePipeline,
    go: ComputePipeline,
    links: ComputePipeline,
    cells: ComputePipeline,
    keep: ComputePipeline,
    face: ComputePipeline,
}

fn entry(binding: u32, ty: BufferBindingType, has_dynamic_offset: bool) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::COMPUTE,
        ty: BindingType::Buffer {
            ty,
            has_dynamic_offset,
            min_binding_size: None,
        },
        count: None,
    }
}

impl Solver {
    pub fn new(device: &Device) -> Self {
        let read = |binding| {
            entry(
                binding,
                BufferBindingType::Storage { read_only: true },
                false,
            )
        };
        let write = |binding| {
            entry(
                binding,
                BufferBindingType::Storage { read_only: false },
                false,
            )
        };
        let layout = |label, entries: &[BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let step = entry(0, BufferBindingType::Uniform, true);
        let own = [
            step,
            write(1),
            write(2),
            write(3),
            read(4),
            read(5),
            read(6),
        ];
        let own = layout("soft", &own);
        let group = layout("soft group", &[read(0)]);
        let shader = device.create_shader_module(include_wgsl!("solver.wgsl"));
        let program = |name, layouts: &[Option<&BindGroupLayout>]| {
            let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some(name),
                bind_group_layouts: layouts,
                ..Default::default()
            });
            device.create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some(name),
                layout: Some(&layout),
                module: &shader,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let alone = [Some(&own)];
        let with_group = [Some(&own), Some(&group)];
        Self {
            begin: program("begin", &alone),
            go: program("go", &alone),
            links: program("hold_links", &with_group),
            cells: program("hold_cells", &with_group),
            keep: program("keep", &alone),
            face: program("face", &alone),
            own,
            group,
        }
    }
}

/// A place and a face, as the shader has them.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Two([[f32; 4]; 2]);

/// One soft thing.
pub struct Soft {
    /// Where the particles are, each as four numbers, the last how light it is.
    pub places: Buffer,
    /// Where they were at the end of the tick before, and which way they face, four numbers each.
    pub shown: Buffer,
    /// One `Goal` for each, for those that write them on the GPU.
    pub goals: Buffer,
    capsules: Buffer,
    steps: Buffer,
    own: BindGroup,
    links: Vec<(BindGroup, u32)>,
    cells: Vec<(BindGroup, u32)>,
    count: u32,
    /// It has yet to work out which way it faces.
    is_new: bool,
}

impl Soft {
    pub fn new(device: &Device, solver: &Solver, shape: &Shape) -> Self {
        let filled = |label, contents: &[u8], usage| {
            device.create_buffer_init(&BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        let empty = |label, size: usize, usage| {
            device.create_buffer(&BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage,
                mapped_at_creation: false,
            })
        };
        let kept = BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST;
        let count = shape.particles.len();
        let particles: Vec<[f32; 4]> = shape.particles.iter().map(|one| one.to_array()).collect();
        let shown: Vec<Two> = particles.iter().map(|one| Two([*one, [0.0; 4]])).collect();
        let mut ends = 0;
        let starts = shape.fans.iter().map(|fan| {
            ends += fan.len() as u32;
            ends - fan.len() as u32
        });
        let mut fans: Vec<u32> = starts.collect();
        fans.push(ends);
        fans.extend(shape.fans.iter().flatten().flatten());
        let places = filled("soft places", cast_slice(&particles), kept);
        let motions = empty("soft motions", count * size_of::<Two>(), kept);
        let shown = filled("soft shown", cast_slice(&shown), kept);
        let goals = filled("soft goals", cast_slice(&vec![Goal::NONE; count]), kept);
        let capsules = empty("soft capsules", CAPSULES * size_of::<Capsule>(), kept);
        let fans = filled("soft fans", cast_slice(&fans), kept);
        let steps = empty(
            "soft steps",
            STEPS as usize * STRIDE,
            BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        );
        let step = BufferBinding {
            buffer: &steps,
            offset: 0,
            size: NonZeroU64::new(size_of::<Step>() as u64),
        };
        let all = [&places, &motions, &shown, &goals, &capsules, &fans];
        let all = all.iter().map(|buffer| buffer.as_entire_binding());
        let all = std::iter::once(wgpu::BindingResource::Buffer(step)).chain(all);
        let entries: Vec<BindGroupEntry> = (0..)
            .zip(all)
            .map(|(binding, resource)| BindGroupEntry { binding, resource })
            .collect();
        let own = device.create_bind_group(&BindGroupDescriptor {
            label: Some("soft"),
            layout: &solver.own,
            entries: &entries,
        });
        Self {
            links: groups(device, solver, &shape.links),
            cells: groups(device, solver, &shape.cells),
            count: count as u32,
            is_new: true,
            places,
            shown,
            goals,
            capsules,
            steps,
            own,
        }
    }

    /// Goes on by a tick. `goals` are one for each particle; without them it goes by what its buffer has. Of the capsules
    /// it takes no more than `CAPSULES`, and of the steps no more than `STEPS`.
    pub fn tick(
        &mut self,
        device: &Device,
        solver: &Solver,
        encoder: &mut CommandEncoder,
        tick: &Tick,
        goals: Option<&[Goal]>,
        capsules: &[Capsule],
    ) {
        let capsules = &capsules[..capsules.len().min(CAPSULES)];
        let tick = Tick {
            steps: tick.steps.clamp(1, STEPS),
            ..*tick
        };
        let mut steps = vec![0; tick.steps as usize * STRIDE];
        for (index, place) in steps.as_chunks_mut::<STRIDE>().0.iter_mut().enumerate() {
            let step = tick.step(index as u32, capsules.len());
            place[..size_of::<Step>()].copy_from_slice(bytes_of(&step));
        }
        // Copied by the encoder, as several ticks may be in one.
        let new: [(&[u8], &Buffer); 3] = [
            (&steps, &self.steps),
            (cast_slice(capsules), &self.capsules),
            (goals.map_or(&[], cast_slice), &self.goals),
        ];
        for (bytes, buffer) in new.into_iter().filter(|(bytes, _)| !bytes.is_empty()) {
            let from = device.create_buffer_init(&BufferInitDescriptor {
                label: Some("soft news"),
                contents: bytes,
                usage: BufferUsages::COPY_SRC,
            });
            encoder.copy_buffer_to_buffer(&from, 0, buffer, 0, bytes.len() as u64);
        }

        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("soft"),
            timestamp_writes: None,
        });
        let run = |pass: &mut ComputePass, program: &ComputePipeline, count: u32| {
            pass.set_pipeline(program);
            pass.dispatch_workgroups(count.div_ceil(TOGETHER), 1, 1);
        };
        pass.set_bind_group(0, &self.own, &[0]);
        if std::mem::take(&mut self.is_new) {
            run(&mut pass, &solver.face, self.count);
        }
        run(&mut pass, &solver.begin, self.count);
        for step in 0..tick.steps {
            pass.set_bind_group(0, &self.own, &[step * STRIDE as u32]);
            run(&mut pass, &solver.go, self.count);
            for (program, groups) in [(&solver.links, &self.links), (&solver.cells, &self.cells)] {
                for (group, count) in groups {
                    pass.set_bind_group(1, group, &[]);
                    run(&mut pass, program, *count);
                }
            }
            run(&mut pass, &solver.keep, self.count);
        }
        run(&mut pass, &solver.face, self.count);
    }
}

/// Each group as the shader takes it, with how many are in it.
fn groups<T: Pod>(device: &Device, solver: &Solver, all: &Groups<T>) -> Vec<(BindGroup, u32)> {
    let bind = |range: &std::ops::Range<usize>| {
        let buffer = device.create_buffer_init(&BufferInitDescriptor {
            label: Some("soft group"),
            contents: cast_slice(&all.all[range.clone()]),
            usage: BufferUsages::STORAGE,
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("soft group"),
            layout: &solver.group,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        (group, range.len() as u32)
    };
    all.groups.iter().map(bind).collect()
}
