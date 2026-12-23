//! Hands each rendered frame to the editor: a GPU copy into a free exported buffer, a wait until the GPU is done, a
//! message. The wait is on a thread of its own, so the next frame is not held up.

use std::{
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Instant,
};

use bevy::{
    prelude::*,
    render::{
        RenderApp,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        renderer::{RenderAdapterInfo, RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue},
        texture::GpuImage,
    },
};
use locus_view::{GPU, RING, Socket, ToEditor};

use super::{
    dmabuf::{self, Exported},
    ring::{Ring, SlotEvent},
};

/// What the camera draws into, and the newest input the frame reflects.
#[derive(Resource, Clone, ExtractResource)]
#[extract_app(RenderApp)]
pub struct Viewport {
    pub image: Handle<Image>,
    pub input_seq: u64,
}

/// (ring, slot, what happened to it)
pub type SlotNews = (u32, usize, SlotEvent);

struct Submitted {
    ring: u32,
    slot: usize,
    input_seq: u64,
    index: wgpu::SubmissionIndex,
    at: Instant,
}

#[derive(Resource)]
struct Exporter {
    socket: Arc<Socket>,
    ring: Ring<wgpu::Texture>,
    news: Mutex<Receiver<SlotNews>>,
    submitted: Sender<Submitted>,
    /// Frames drawn while every buffer was out: the editor never saw them.
    dropped: u64,
}

pub struct ExportPlugin {
    pub socket: Arc<Socket>,
    /// Both ends: the socket's reader sends releases here too.
    pub news: Mutex<Option<(Sender<SlotNews>, Receiver<SlotNews>)>>,
}

impl Plugin for ExportPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(ExtractResourcePlugin::<Viewport>::default());
    }

    // Here, as the device exists only once the plugins are ready.
    fn finish(&self, app: &mut App) {
        let render = app.sub_app_mut(RenderApp);
        let ours = &render.world().resource::<RenderAdapterInfo>().name;
        // Bevy takes the nearest it has when there is no such GPU.
        if let Ok(theirs) = std::env::var(GPU)
            && !theirs.eq_ignore_ascii_case(ours)
        {
            fail(
                &self.socket,
                format!(
                    "The editor draws on \"{theirs}\" and the engine on \"{ours}\". They share frames in GPU memory, so both must use one GPU, through Vulkan."
                ),
            );
        }
        let device = render.world().resource::<RenderDevice>().clone();
        let (news_sender, news) = (self.news.lock().unwrap().take()).expect("finished once");
        let (submitted, work) = mpsc::channel();
        let socket = self.socket.clone();
        thread::spawn(move || finish_frames(&device, &socket, &news_sender, &work));
        render
            .insert_resource(Exporter {
                socket: self.socket.clone(),
                ring: Ring::new(0, []),
                news: Mutex::new(news),
                submitted,
                dropped: 0,
            })
            .add_systems(RenderGraph, export.in_set(RenderGraphSystems::Finish));
    }
}

fn export(
    mut exporter: ResMut<Exporter>,
    viewport: Option<Res<Viewport>>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let exporter = &mut *exporter;
    for (ring, slot, event) in exporter.news.get_mut().unwrap().try_iter() {
        if !exporter.ring.apply(ring, slot, event) {
            warn!("buffer {slot} of ring {ring} can't be {event:?} now");
        }
    }
    let Some((viewport, image)) = viewport.and_then(|viewport| {
        let image = images.get(&viewport.image)?;
        Some((viewport, image))
    }) else {
        return;
    };
    let size = image.texture_descriptor.size;
    let fits = (exporter.ring.free()).is_none_or(|(_, texture)| texture.size() == size);
    // An empty ring is the one before the first frame. With every buffer out, the check waits for one to come back.
    if exporter.ring.id == 0 || !fits {
        exporter.ring = match new_ring(
            exporter.ring.id + 1,
            device.wgpu_device(),
            size,
            &exporter.socket,
        ) {
            Ok(ring) => ring,
            Err(error) => fail(
                &exporter.socket,
                format!("It can't share frames with the editor: {error}."),
            ),
        };
    }
    let ring = &mut exporter.ring;
    let Some((slot, target)) = ring.free() else {
        exporter.dropped += 1;
        debug!("no free buffer, {} frames dropped so far", exporter.dropped);
        return;
    };
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_texture(image.texture.as_image_copy(), target.as_image_copy(), size);
    // Where `hand_over` starts from.
    encoder.transition_resources(
        std::iter::empty(),
        std::iter::once(wgpu::wgt::TextureTransition {
            texture: target,
            selector: None,
            state: wgpu::TextureUses::RESOURCE,
        }),
    );
    let at = Instant::now();
    let gpu = device.wgpu_device();
    let index = queue.submit([
        dmabuf::take(gpu, target),
        encoder.finish(),
        dmabuf::hand_over(gpu, target),
    ]);
    let id = ring.id;
    ring.apply(id, slot, SlotEvent::Submitted);
    // The thread ends only with the process.
    let _ = exporter.submitted.send(Submitted {
        ring: id,
        slot,
        input_seq: viewport.input_seq,
        index,
        at,
    });
}

/// Ends the engine, and tells the editor why.
fn fail(socket: &Socket, why: String) -> ! {
    error!("{why}");
    // Fails when the editor is gone too.
    let _ = socket.send(&ToEditor::Failed { why }, &[]);
    std::process::exit(1);
}

fn new_ring(
    ring: u32,
    device: &wgpu::Device,
    size: wgpu::Extent3d,
    socket: &Socket,
) -> Result<Ring<wgpu::Texture>, String> {
    let buffers = (0..RING)
        .map(|_| dmabuf::export(device, size.width, size.height))
        .collect::<Result<Vec<Exported>, _>>()?;
    let message = ToEditor::Ring {
        ring,
        width: size.width,
        height: size.height,
        fourcc: dmabuf::FOURCC,
        // The driver picks from one list for images that are alike, so they have one layout.
        modifier: buffers[0].modifier,
        layouts: buffers.iter().map(|buffer| buffer.layout).collect(),
    };
    info!("{message:?}");
    let fds: Vec<_> = buffers
        .iter()
        .map(|buffer| std::os::fd::AsFd::as_fd(&buffer.fd))
        .collect();
    (socket.send(&message, &fds)).map_err(|error| error.to_string())?;
    Ok(Ring::new(
        ring,
        buffers.into_iter().map(|buffer| buffer.texture),
    ))
}

fn finish_frames(
    device: &RenderDevice,
    socket: &Socket,
    news: &Sender<SlotNews>,
    work: &Receiver<Submitted>,
) {
    for frame in work {
        if let Err(error) = device.poll(wgpu::PollType::Wait {
            submission_index: Some(frame.index),
            timeout: None,
        }) {
            error!("the GPU did not finish a frame: {error}");
            std::process::exit(1);
        }
        let finish_us = frame.at.elapsed().as_micros() as u64;
        // Before the message, as the editor's release can only come after it.
        let _ = news.send((frame.ring, frame.slot, SlotEvent::Finished));
        let message = ToEditor::Frame {
            ring: frame.ring,
            slot: frame.slot,
            input_seq: frame.input_seq,
            finish_us,
        };
        if socket.send(&message, &[]).is_err() {
            // The editor is gone; the reader sees the same and quits.
            return;
        }
    }
}
