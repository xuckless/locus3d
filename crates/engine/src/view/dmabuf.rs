//! A texture whose memory another process can read: a VkImage laid out by a DRM format modifier, exported as a dmabuf
//! and wrapped as a wgpu texture.

use std::os::fd::{FromRawFd, OwnedFd};

use ash::{
    ext::{image_drm_format_modifier, queue_family_foreign},
    khr::external_memory_fd,
    vk,
};
use bevy::render::renderer::raw_vulkan_init::RawVulkanInitSettings;
use locus_view::Layout;
use wgpu::{TextureFormat, TextureUsages, TextureUses, hal::api::Vulkan};

const DMA_BUF: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT;
/// The one format, by its three names. sRGB-encoded bytes, as the editor's own window holds.
pub const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
const VK_FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;
pub const FOURCC: u32 = u32::from_le_bytes(*b"XB24");
/// The frame is copied in. Sampling is what the editor does with it.
const USAGE: TextureUsages = TextureUsages::COPY_DST.union(TextureUsages::TEXTURE_BINDING);
const VK_USAGE: vk::ImageUsageFlags = vk::ImageUsageFlags::from_raw(
    vk::ImageUsageFlags::TRANSFER_DST.as_raw() | vk::ImageUsageFlags::SAMPLED.as_raw(),
);

pub struct Exported {
    pub texture: wgpu::Texture,
    pub fd: OwnedFd,
    pub modifier: u64,
    pub layout: Layout,
}

/// The layouts this GPU can copy into, sample and export. LiveImage takes those of one plane only.
fn modifiers(hal: &wgpu::hal::vulkan::Device) -> Vec<u64> {
    let instance = hal.shared_instance().raw_instance();
    let physical = hal.raw_physical_device();
    let query = |list: &mut vk::DrmFormatModifierPropertiesListEXT| {
        let mut properties = vk::FormatProperties2::default().push_next(list);
        // SAFETY: the physical device is the live device's own.
        unsafe {
            instance.get_physical_device_format_properties2(physical, VK_FORMAT, &mut properties)
        };
    };
    let mut count = vk::DrmFormatModifierPropertiesListEXT::default();
    query(&mut count);
    let mut known = vec![Default::default(); count.drm_format_modifier_count as usize];
    query(
        &mut vk::DrmFormatModifierPropertiesListEXT::default()
            .drm_format_modifier_properties(&mut known),
    );
    let needed = vk::FormatFeatureFlags::SAMPLED_IMAGE | vk::FormatFeatureFlags::TRANSFER_DST;
    let exports = |modifier: u64| {
        let mut layout = vk::PhysicalDeviceImageDrmFormatModifierInfoEXT::default()
            .drm_format_modifier(modifier)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        let mut external =
            vk::PhysicalDeviceExternalImageFormatInfo::default().handle_type(DMA_BUF);
        let info = vk::PhysicalDeviceImageFormatInfo2::default()
            .format(VK_FORMAT)
            .ty(vk::ImageType::TYPE_2D)
            .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
            .usage(VK_USAGE)
            .push_next(&mut layout)
            .push_next(&mut external);
        let mut memory = vk::ExternalImageFormatProperties::default();
        let mut properties = vk::ImageFormatProperties2::default().push_next(&mut memory);
        // SAFETY: as above.
        let supported = unsafe {
            instance.get_physical_device_image_format_properties2(physical, &info, &mut properties)
        };
        supported.is_ok()
            && (memory.external_memory_properties.external_memory_features)
                .contains(vk::ExternalMemoryFeatureFlags::EXPORTABLE)
    };
    known
        .iter()
        .filter(|known| {
            known.drm_format_modifier_plane_count == 1
                && (known.drm_format_modifier_tiling_features).contains(needed)
        })
        .map(|known| known.drm_format_modifier)
        .filter(|modifier| exports(*modifier))
        .collect()
}

/// A new exported texture. An error leaks what was made before it: the engine stops on one.
pub fn export(device: &wgpu::Device, width: u32, height: u32) -> Result<Exported, String> {
    // SAFETY: the device is not destroyed through the guard.
    let hal = unsafe { device.as_hal::<Vulkan>() }.ok_or("the renderer is not on Vulkan")?;
    if !(device.features()).contains(wgpu::Features::VULKAN_EXTERNAL_MEMORY_DMA_BUF) {
        return Err("the GPU's driver has no dmabuf export".into());
    }
    let modifiers = modifiers(&hal);
    if modifiers.is_empty() {
        return Err("no exportable layout of one plane".into());
    }
    let (raw, instance) = (hal.raw_device(), hal.shared_instance().raw_instance());
    let failed = |what: &'static str| move |error: vk::Result| format!("{what}: {error}");

    let mut layouts =
        vk::ImageDrmFormatModifierListCreateInfoEXT::default().drm_format_modifiers(&modifiers);
    let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(DMA_BUF);
    let info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(VK_FORMAT)
        .extent(vk::Extent3D {
            width,
            height,
            depth: 1,
        })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
        .usage(VK_USAGE)
        .push_next(&mut external)
        .push_next(&mut layouts);
    // SAFETY: the device has the extensions these structures need (the feature checked above), and every handle below
    // is this device's own.
    let (image, memory, fd, modifier, plane) = unsafe {
        let image = raw.create_image(&info, None).map_err(failed("image"))?;
        let needs = raw.get_image_memory_requirements(image);
        let types = instance.get_physical_device_memory_properties(hal.raw_physical_device());
        let memory_type = (types.memory_types_as_slice().iter().enumerate())
            .position(|(index, memory_type)| {
                needs.memory_type_bits & (1 << index) != 0
                    && (memory_type.property_flags).contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
            })
            .ok_or("no GPU memory type fits")?;
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
        let mut exported = vk::ExportMemoryAllocateInfo::default().handle_types(DMA_BUF);
        let allocation = vk::MemoryAllocateInfo::default()
            .allocation_size(needs.size)
            .memory_type_index(memory_type as u32)
            .push_next(&mut dedicated)
            .push_next(&mut exported);
        let memory = (raw.allocate_memory(&allocation, None)).map_err(failed("memory"))?;
        raw.bind_image_memory(image, memory, 0)
            .map_err(failed("bind"))?;

        let get_fd = vk::MemoryGetFdInfoKHR::default()
            .memory(memory)
            .handle_type(DMA_BUF);
        let fd = external_memory_fd::Device::new(instance, raw)
            .get_memory_fd(&get_fd)
            .map_err(failed("export"))?;
        let mut chosen = vk::ImageDrmFormatModifierPropertiesEXT::default();
        image_drm_format_modifier::Device::new(instance, raw)
            .get_image_drm_format_modifier_properties(image, &mut chosen)
            .map_err(failed("modifier"))?;
        let plane = raw.get_image_subresource_layout(
            image,
            vk::ImageSubresource::default().aspect_mask(vk::ImageAspectFlags::MEMORY_PLANE_0_EXT),
        );
        (
            image,
            memory,
            OwnedFd::from_raw_fd(fd),
            chosen.drm_format_modifier,
            plane,
        )
    };

    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    // SAFETY: the image was made by this description, and wgpu owns it and its memory from here.
    let texture = unsafe {
        let texture = hal.texture_from_raw(
            image,
            &wgpu::hal::TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: TextureUses::COPY_DST | TextureUses::RESOURCE,
                memory_flags: wgpu::hal::MemoryFlags::empty(),
                view_formats: Vec::new(),
            },
            None,
            wgpu::hal::vulkan::TextureMemory::Dedicated(memory),
        );
        device.create_texture_from_hal::<Vulkan>(
            texture,
            &wgpu::TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: USAGE,
                view_formats: &[],
            },
            // What `take` makes true at the start of every frame.
            TextureUses::RESOURCE,
        )
    };
    Ok(Exported {
        texture,
        fd,
        modifier,
        layout: Layout {
            offset: plane.offset as u32,
            stride: plane.row_pitch as u32,
        },
    })
}

/// For Bevy's renderer, before it starts: turns on the extension that names the queues of other drivers, where there is
/// one. wgpu does that for nobody.
pub fn vulkan_settings() -> RawVulkanInitSettings {
    let mut settings = RawVulkanInitSettings::default();
    // SAFETY: it only adds an extension, and one that the device has.
    unsafe {
        settings.add_create_device_callback(|device, adapter, _| {
            if adapter
                .physical_device_capabilities()
                .supports_extension(queue_family_foreign::NAME)
            {
                device.extensions.push(queue_family_foreign::NAME);
            }
        });
    }
    settings
}

/// One barrier: the layouts and, if it passes to another owner, the queue families, each before and after.
type Step = ([vk::ImageLayout; 2], Option<[u32; 2]>);

/// The layout wgpu holds the texture to be in between two frames.
const AT_REST: vk::ImageLayout = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;

/// Commands to submit before a frame is copied in. Every pixel is overwritten, so nothing has to be taken back from the
/// editor: the old content is let go of.
pub fn take(device: &wgpu::Device, texture: &wgpu::Texture) -> wgpu::CommandBuffer {
    barriers(device, texture, |_, _| {
        vec![([vk::ImageLayout::UNDEFINED, AT_REST], None)]
    })
}

/// Commands to submit after it: the editor's renderer takes the buffer over in `GENERAL` (Parallax,
/// `LiveImageFrame::from_dmabuf`). Both halves of a transfer must name the same layouts, so the change is a step of its own.
pub fn hand_over(device: &wgpu::Device, texture: &wgpu::Texture) -> wgpu::CommandBuffer {
    const OUTSIDE: vk::ImageLayout = vk::ImageLayout::GENERAL;
    barriers(device, texture, |ours, theirs| {
        vec![
            ([AT_REST, OUTSIDE], None),
            ([OUTSIDE, OUTSIDE], Some([ours, theirs])),
        ]
    })
}

fn barriers(
    device: &wgpu::Device,
    texture: &wgpu::Texture,
    steps: impl FnOnce(u32, u32) -> Vec<Step>,
) -> wgpu::CommandBuffer {
    let mut encoder = device.create_command_encoder(&Default::default());
    // SAFETY: nothing is destroyed through the guards, only barriers are recorded, and wgpu keeps the texture until the copy
    // submitted with them is done.
    unsafe {
        let hal = device
            .as_hal::<Vulkan>()
            .expect("the texture was exported from Vulkan");
        let image = texture.as_hal::<Vulkan>().expect("as above").raw_handle();
        let theirs = match hal
            .enabled_device_extensions()
            .contains(&queue_family_foreign::NAME)
        {
            true => vk::QUEUE_FAMILY_FOREIGN_EXT,
            false => vk::QUEUE_FAMILY_EXTERNAL,
        };
        let steps = steps(hal.queue_family_index(), theirs);
        encoder.as_hal_mut::<Vulkan, _, _>(|encoder| {
            let commands = encoder.expect("as above").raw_handle();
            for ([from, to], owners) in steps {
                let [owner, next] = owners.unwrap_or([vk::QUEUE_FAMILY_IGNORED; 2]);
                let barrier = vk::ImageMemoryBarrier::default()
                    .image(image)
                    .subresource_range(vk::ImageSubresourceRange {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        base_mip_level: 0,
                        level_count: 1,
                        base_array_layer: 0,
                        layer_count: 1,
                    })
                    .old_layout(from)
                    .new_layout(to)
                    .src_queue_family_index(owner)
                    .dst_queue_family_index(next)
                    .src_access_mask(vk::AccessFlags::MEMORY_WRITE)
                    .dst_access_mask(vk::AccessFlags::MEMORY_READ | vk::AccessFlags::MEMORY_WRITE);
                hal.raw_device().cmd_pipeline_barrier(
                    commands,
                    vk::PipelineStageFlags::ALL_COMMANDS,
                    vk::PipelineStageFlags::ALL_COMMANDS,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[barrier],
                );
            }
        });
    }
    encoder.finish()
}
