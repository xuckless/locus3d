//! A texture whose memory another process can read: a VkImage laid out by a DRM format modifier, exported as a dmabuf
//! and wrapped as a wgpu texture.

use std::os::fd::{FromRawFd, OwnedFd};

use ash::{ext::image_drm_format_modifier, khr::external_memory_fd, vk};
use viewport_wire::Layout;
use wgpu::{TextureFormat, TextureUsages, TextureUses, hal::api::Vulkan};

const DMA_BUF: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT;
/// The one format, by its three names. sRGB-encoded bytes, as the editor's own window holds.
pub const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
const VK_FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;
pub const FOURCC: u32 = u32::from_le_bytes(*b"XB24");
/// The frame is copied in, and the last state is the one the editor's import takes it to be in.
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
            TextureUses::UNINITIALIZED,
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
