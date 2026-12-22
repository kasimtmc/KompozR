//! (stage 17 V7) Decoders' frames imported where they are: a frame's buffer (a dmabuf on Linux: VA-API's, NVDEC's,
//! V4L2's) bound to an image of its own format — multi-planar YCbCr (NV12, P010, I420) or RGB — with the layout and
//! DRM format modifier the decoder gave it (VK_EXT_external_memory_dma_buf, VK_EXT_image_drm_format_modifier), no
//! copy made; each plane a view of its own (R8 / RG8 / R16 / RG16) the renderer samples (shaders/video.slang makes it
//! RGB). Android's `AHardwareBuffer`s and Windows' shared D3D11 textures come in the same way (their own modules'
//! imports, into the same cache).
//!
//! A decoder hands over a pool of buffers again and again: each is imported once (by the frame's `buffer_id`, or
//! the dmabuf's inode) and kept while it keeps coming, let go of after [`STALE_FRAMES`] frames without it. Each use,
//! the image is taken from the decoder's queue (a queue family ownership acquire from VK_QUEUE_FAMILY_FOREIGN_EXT, as
//! the buffer is written by another device or driver), and handed back at the frame's end; the decoder's writes are
//! waited for through the dmabuf's own fences (a sync file exported from it, imported as a semaphore the frame's
//! submission waits on) where the kernel and the device can, else as the decoder synchronizes before handing it over.

// (Apple's and the web's devices are others: the cache's machinery is Vulkan's on Linux, Windows and Android.)
#![cfg_attr(not(any(windows, unix)), allow(dead_code, unused_imports))]

use super::VulkanDevice;
use super::frame::Deletion;
use super::texture::VkTexture;
#[cfg(any(windows, unix))]
use crate::device::log;
use crate::device::{Format, TextureId, TextureUsage};
#[cfg(target_os = "android")]
use crate::device::{MAX_TEXTURES, MAX_UNIFORMS};
use ash::vk;
#[cfg(any(windows, unix))]
use kompoz_graphics::external::ExternalBuffer as VideoBuffer;
#[cfg(all(unix, not(target_os = "android")))]
use kompoz_graphics::external::drm as fourcc;
use kompoz_graphics::external::{ExternalImage, PlanarFormat as VideoPixelFormat};
use std::collections::HashMap;

/// Frames an import is kept without its buffer coming back (a decoder's pool comes round in a few).
pub(super) const STALE_FRAMES: u64 = 120;

/// What the device can import (its extensions, enabled when it has them).
#[derive(Default, Clone, Copy, Debug)]
pub(super) struct ExternalSupport {
    #[cfg_attr(not(all(unix, not(target_os = "android"))), allow(dead_code))]
    pub dma_buf: bool,
    #[cfg_attr(windows, allow(dead_code))] // (Direct3D's textures come from this device's other API: EXTERNAL)
    pub foreign_queue: bool,
    #[cfg_attr(not(all(unix, not(target_os = "android"))), allow(dead_code))]
    pub sync_fd: bool,
    /// (stage 20) Memory exported as opaque file descriptors (images for CUDA: cuda.rs).
    #[cfg_attr(not(all(unix, not(target_vendor = "apple"), not(target_os = "android"))), allow(dead_code))]
    pub opaque_fd: bool,
    #[cfg_attr(not(windows), allow(dead_code))]
    pub win32: bool,
    pub ycbcr: bool,
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub ahb: bool,
}

/// One buffer imported: its images (one multi-planar, or one a plane) with the aspects barriers name (COLOR, or each
/// plane's of a disjoint image), its memory, the plane views (as textures), and when it was last used.
pub(super) struct Imported {
    pub images: Vec<(vk::Image, vk::ImageAspectFlags)>,
    pub memories: Vec<vk::DeviceMemory>,
    pub planes: Vec<TextureId>,
    /// What it was made for: its format, size and modifier (another frame of the same id but other: made again).
    #[cfg_attr(not(any(windows, all(unix, not(target_os = "android")))), allow(dead_code))]
    // (read by the imports)
    pub key: (VideoPixelFormat, i32, i32, u64),
    pub used: u64,
    /// Taken from the decoder's queue this frame (handed back at its end).
    pub acquired: bool,
    /// A sampler YCbCr conversion it is sampled through (Android's external formats), if any.
    pub conversion: vk::SamplerYcbcrConversion,
    /// The queue family it is taken from and handed back to (FOREIGN: another device's or driver's, EXTERNAL:
    /// another API's on this device, Direct3D's, CUDA's).
    pub queue: u32,
    /// (stage 20) Images the device made and exported to CUDA (cuda.rs: a frame in CUDA's memory copied into them),
    /// their descriptors closed when they go; none for an import.
    #[cfg_attr(not(all(unix, not(target_vendor = "apple"), not(target_os = "android"))), allow(dead_code))]
    pub cuda: Vec<kompoz_graphics::external::CudaTarget>,
    /// (stage 20) The CUDA frame (its id) copied into them last; 0: none.
    #[cfg_attr(not(all(unix, not(target_vendor = "apple"), not(target_os = "android"))), allow(dead_code))]
    pub holds: u64,
}

/// A sampler YCbCr conversion and what samples through it: its immutable sampler, the set and pipeline layouts with
/// it at slot 0 (binding 1). Made once per decoder format, kept with the device.
#[derive(Clone, Copy)]
pub(super) struct YcbcrLayout {
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub key: u64,
    pub conversion: vk::SamplerYcbcrConversion,
    pub sampler: vk::Sampler,
    pub set_layout: vk::DescriptorSetLayout,
    pub pipeline_layout: vk::PipelineLayout,
}

/// The imports, by buffer.
#[derive(Default)]
pub(super) struct ExternalImports {
    /// The YCbCr conversions' layouts, by key; the textures sampled through one, and the pipelines made with one.
    pub ycbcr_layouts: HashMap<u64, YcbcrLayout>,
    pub conversions: HashMap<TextureId, u64>,
    pub pipelines: HashMap<u64, u64>,
    pub entries: HashMap<u64, Imported>,
    /// Frames begun (the clock imports age by).
    pub frame: u64,
    /// Semaphores the frame's next submission waits on (the decoder's writes), made for this frame.
    pub waits: Vec<vk::Semaphore>,
}

/// A frame's multi-planar format and its planes' view formats.
#[cfg_attr(target_os = "android", allow(dead_code))] // (Android's buffers have the driver's formats)
pub(super) fn plane_formats(format: VideoPixelFormat) -> Option<(vk::Format, &'static [(vk::Format, Format)])> {
    use vk::Format as F;
    Some(match format {
        VideoPixelFormat::Nv12 => {
            (F::G8_B8R8_2PLANE_420_UNORM, &[(F::R8_UNORM, Format::R8), (F::R8G8_UNORM, Format::Rg8)])
        }
        VideoPixelFormat::P010 | VideoPixelFormat::P012 | VideoPixelFormat::P016 => {
            (F::G16_B16R16_2PLANE_420_UNORM, &[(F::R16_UNORM, Format::R16), (F::R16G16_UNORM, Format::Rg16)])
        }
        VideoPixelFormat::I420 => (
            F::G8_B8_R8_3PLANE_420_UNORM,
            &[(F::R8_UNORM, Format::R8), (F::R8_UNORM, Format::R8), (F::R8_UNORM, Format::R8)],
        ),
        VideoPixelFormat::I010 => (
            F::G16_B16_R16_3PLANE_420_UNORM,
            &[(F::R16_UNORM, Format::R16), (F::R16_UNORM, Format::R16), (F::R16_UNORM, Format::R16)],
        ),
        VideoPixelFormat::Bgra8 => (F::B8G8R8A8_UNORM, &[(F::B8G8R8A8_UNORM, Format::Bgra8)]),
        VideoPixelFormat::Rgba8 => (F::R8G8B8A8_UNORM, &[(F::R8G8B8A8_UNORM, Format::Rgba8)]),
        VideoPixelFormat::Rgb10a2 => (F::A2B10G10R10_UNORM_PACK32, &[(F::A2B10G10R10_UNORM_PACK32, Format::Rgb10a2)]),
        VideoPixelFormat::Rgba16f => (F::R16G16B16A16_SFLOAT, &[(F::R16G16B16A16_SFLOAT, Format::Rgba16f)]),
        // (software decoders' layouts, in memory: never imported)
        _ => return None,
    })
}

#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
pub(super) mod unix {
    use std::os::raw::{c_int, c_ulong, c_void};

    unsafe extern "C" {
        fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
        fn dup(fd: c_int) -> c_int;
        fn close(fd: c_int) -> c_int;
        fn fstat(fd: c_int, buf: *mut c_void) -> c_int;
    }

    /// A duplicate of `fd` (what an import takes ownership of), or none.
    pub fn duplicate(fd: i32) -> Option<i32> {
        // SAFETY: dup of a descriptor the caller holds open.
        let d = unsafe { dup(fd) };
        (d >= 0).then_some(d)
    }

    pub fn close_fd(fd: i32) {
        // SAFETY: a descriptor this module opened and nothing else holds.
        unsafe { close(fd) };
    }

    /// The file's identity (device and inode): what tells a dmabuf from another, whatever descriptor it is open as.
    pub fn identity(fd: i32) -> Option<(u64, u64)> {
        // (struct stat's st_dev and st_ino are its first two fields on every Linux ABI: dev_t then ino_t, 64-bit on
        // 64-bit targets; on 32-bit ones st_dev is 64-bit and st_ino comes after padding — read through `libc`'s
        // layouts there would be needed, so only 64-bit targets tell buffers apart this way.)
        if cfg!(not(target_pointer_width = "64")) {
            return None;
        }
        let mut buf = [0u64; 32];
        // SAFETY: fstat writes a struct stat (under 256 bytes) into the buffer.
        let ok = unsafe { fstat(fd, buf.as_mut_ptr().cast()) } == 0;
        ok.then(|| (buf[0], buf[1]))
    }

    /// A sync file of the dmabuf's fences for reading (DMA_BUF_IOCTL_EXPORT_SYNC_FILE, Linux 6.0): signaled once
    /// what writes it (the decoder) is done; none where the kernel can't.
    pub fn export_sync_file(fd: i32) -> Option<i32> {
        #[repr(C)]
        struct ExportSyncFile {
            flags: u32,
            fd: i32,
        }
        const DMA_BUF_SYNC_READ: u32 = 1;
        // _IOWR('b', 2, struct dma_buf_export_sync_file)
        const DMA_BUF_IOCTL_EXPORT_SYNC_FILE: c_ulong = 0xC008_6202;
        let mut arg = ExportSyncFile { flags: DMA_BUF_SYNC_READ, fd: -1 };
        // SAFETY: the ioctl writes the struct it is given; on failure nothing is opened.
        let r = unsafe { ioctl(fd, DMA_BUF_IOCTL_EXPORT_SYNC_FILE, &mut arg as *mut ExportSyncFile) };
        (r == 0 && arg.fd >= 0).then_some(arg.fd)
    }
}

impl VulkanDevice {
    /// The textures of `frame`'s planes, imported (or as imported before), usable in this frame.
    pub(super) fn import_external(&mut self, frame: &ExternalImage<'_>) -> Option<Vec<TextureId>> {
        match &frame.buffer {
            #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
            VideoBuffer::DmaBuf { planes, fourcc: code, modifier } => {
                if !self.external_support.dma_buf || !fourcc::fits(*code, frame.format) {
                    return None;
                }
                let key = frame
                    .buffer_id
                    .or_else(|| unix::identity(planes.first()?.fd).map(|(dev, ino)| dev.rotate_left(32) ^ ino))?;
                let shape = (frame.format, frame.width, frame.height, *modifier);
                if !self.external.entries.get(&key).is_some_and(|e| e.key == shape) {
                    self.drop_import(key);
                    let imported = self.import_dmabuf(frame, planes, *modifier)?;
                    self.external.entries.insert(key, imported);
                }
                self.wait_for_dmabuf(planes.first()?.fd);
                self.use_import(key)
            }
            #[cfg(target_os = "android")]
            VideoBuffer::AndroidHardwareBuffer { buffer, .. } => self.import_ahb(frame, buffer.0),
            #[cfg(windows)]
            VideoBuffer::D3D11Texture { handle } => {
                if !self.external_support.win32 {
                    return None;
                }
                let key = frame.buffer_id.unwrap_or(handle.0 as u64);
                let shape = (frame.format, frame.width, frame.height, 0);
                if !self.external.entries.get(&key).is_some_and(|e| e.key == shape) {
                    self.drop_import(key);
                    let imported = self.import_d3d11(frame, handle.0)?;
                    self.external.entries.insert(key, imported);
                }
                self.use_import(key)
            }
            // (stage 20) a frame in CUDA's memory: copied by CUDA into images of the device's own
            #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
            VideoBuffer::Cuda { frame: cuda } => self.import_cuda(frame, cuda.as_ref()),
            _ => None,
        }
    }

    /// Its adapter's LUID (VkPhysicalDeviceIDProperties), if the driver says it.
    #[cfg(windows)]
    pub(super) fn adapter_luid(&self) -> Option<[u8; 8]> {
        if !self.external_support.win32 {
            return None;
        }
        let mut id = vk::PhysicalDeviceIDProperties::default();
        let mut props = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
        // SAFETY: a query of the instance's physical device (Vulkan 1.1: core).
        unsafe { self.instance.instance.get_physical_device_properties2(self.choice.physical, &mut props) };
        (id.device_luid_valid == vk::TRUE).then_some(id.device_luid)
    }

    /// A shared Direct3D 11 texture (its NT handle: the decoder's, open while the frame lives) imported where it is
    /// (VK_KHR_external_memory_win32, D3D11_TEXTURE: a dedicated allocation of the texture's own memory): one RGB
    /// plane, or (stage 18) a YCbCr one's planes — P010 / P016, NV12 — as views of one multi-planar image
    /// (MUTABLE_FORMAT, each plane's view R16 / RG16 or R8 / RG8), where the driver imports it so (its own word:
    /// VkExternalImageFormatProperties); the decoder flushed and waited for its writes before handing the frame over.
    #[cfg(windows)]
    fn import_d3d11(&mut self, frame: &ExternalImage<'_>, handle: usize) -> Option<Imported> {
        let (format, views) = plane_formats(frame.format)?;
        let multi = views.len() > 1;
        if multi && !self.external_support.ycbcr {
            log(&format!(
                "kompoz: video: a shared Direct3D 11 {:?} texture: no multi-planar images here",
                frame.format
            ));
            return None;
        }
        let win32 = self.external_memory_win32.as_ref()?;
        let handle_type = vk::ExternalMemoryHandleTypeFlags::D3D11_TEXTURE;
        let mut list: Vec<vk::Format> = vec![format];
        list.extend(views.iter().map(|v| v.0).filter(|f| *f != format));
        let flags = if multi { vk::ImageCreateFlags::MUTABLE_FORMAT } else { vk::ImageCreateFlags::empty() };
        if multi && !self.d3d11_importable(format, flags, &list, (frame.width, frame.height)) {
            log(&format!(
                "kompoz: video: a {}x{} shared Direct3D 11 {:?} texture can't be imported on this device",
                frame.width, frame.height, frame.format
            ));
            return None;
        }
        let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(handle_type);
        let mut format_list = vk::ImageFormatListCreateInfo::default().view_formats(&list);
        let mut info = vk::ImageCreateInfo::default()
            .flags(flags)
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(vk::Extent3D { width: frame.width as u32, height: frame.height as u32, depth: 1 })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::SAMPLED)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .push_next(&mut external);
        if multi {
            info = info.push_next(&mut format_list);
        }
        // SAFETY: a valid info for the device (VK_KHR_external_memory_win32 enabled; a multi-planar one's import
        // checked supported).
        let image = unsafe { self.device.create_image(&info, None) }.ok()?;
        let mut handle_props = vk::MemoryWin32HandlePropertiesKHR::default();
        // SAFETY: the handle is the frame's shared texture's, open; the handle type the extension's.
        let got =
            unsafe { win32.get_memory_win32_handle_properties(handle_type, handle as vk::HANDLE, &mut handle_props) };
        // SAFETY: the image is the device's.
        let requirements = unsafe { self.device.get_image_memory_requirements(image) };
        let bits = if got.is_ok() {
            handle_props.memory_type_bits & requirements.memory_type_bits
        } else {
            requirements.memory_type_bits
        };
        let memory = self.memory_type(bits).and_then(|type_index| {
            let mut import =
                vk::ImportMemoryWin32HandleInfoKHR::default().handle_type(handle_type).handle(handle as vk::HANDLE);
            let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
            let alloc = vk::MemoryAllocateInfo::default()
                .allocation_size(requirements.size)
                .memory_type_index(type_index)
                .push_next(&mut import)
                .push_next(&mut dedicated);
            // SAFETY: a valid allocation importing the texture's memory (an NT handle: not taken, the decoder's).
            let memory = unsafe { self.device.allocate_memory(&alloc, None) }.ok()?;
            // SAFETY: the memory was imported for this image, bound once.
            if unsafe { self.device.bind_image_memory(image, memory, 0) }.is_err() {
                // SAFETY: nothing uses it.
                unsafe { self.device.free_memory(memory, None) };
                return None;
            }
            Some(memory)
        });
        let plane_aspects = [vk::ImageAspectFlags::PLANE_0, vk::ImageAspectFlags::PLANE_1];
        let mut made: Vec<(vk::ImageView, Format, i32, i32)> = Vec::new();
        if memory.is_some() {
            for (i, &(view_format, plane_format)) in views.iter().enumerate() {
                let aspect = if multi { plane_aspects[i] } else { vk::ImageAspectFlags::COLOR };
                let (w, h) = frame.format.plane_size(i, frame.width, frame.height);
                match self.plane_view(image, view_format, aspect, vk::SamplerYcbcrConversion::null()) {
                    Some(view) => made.push((view, plane_format, w, h)),
                    None => break,
                }
            }
        }
        let Some(memory) = memory.filter(|_| made.len() == views.len()) else {
            // SAFETY: nothing uses them.
            unsafe {
                for (view, ..) in made {
                    self.device.destroy_image_view(view, None);
                }
                if let Some(m) = memory {
                    self.device.free_memory(m, None);
                }
                self.device.destroy_image(image, None);
            }
            log(&format!("kompoz: video: a shared Direct3D 11 texture ({:?}) can't be imported", frame.format));
            return None;
        };
        let planes = self.register_planes(made);
        Some(Imported {
            images: vec![(image, vk::ImageAspectFlags::COLOR)],
            memories: vec![memory],
            planes,
            key: (frame.format, frame.width, frame.height, 0),
            used: self.external.frame,
            acquired: false,
            conversion: vk::SamplerYcbcrConversion::null(),
            queue: vk::QUEUE_FAMILY_EXTERNAL,
            cuda: Vec::new(),
            holds: 0,
        })
    }

    /// (stage 18) Whether an image of `format` with `flags` (and, MUTABLE, viewed as `views`) can be imported from a
    /// shared Direct3D 11 texture at `width` × `height` (the device's own word: VkExternalImageFormatProperties).
    #[cfg(windows)]
    fn d3d11_importable(
        &self,
        format: vk::Format,
        flags: vk::ImageCreateFlags,
        views: &[vk::Format],
        (width, height): (i32, i32),
    ) -> bool {
        let handle_type = vk::ExternalMemoryHandleTypeFlags::D3D11_TEXTURE;
        let mut external_info = vk::PhysicalDeviceExternalImageFormatInfo::default().handle_type(handle_type);
        let mut list = vk::ImageFormatListCreateInfo::default().view_formats(views);
        let mut info = vk::PhysicalDeviceImageFormatInfo2::default()
            .format(format)
            .ty(vk::ImageType::TYPE_2D)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::SAMPLED)
            .flags(flags)
            .push_next(&mut external_info);
        if flags.contains(vk::ImageCreateFlags::MUTABLE_FORMAT) {
            info = info.push_next(&mut list);
        }
        let mut external_props = vk::ExternalImageFormatProperties::default();
        let mut props = vk::ImageFormatProperties2::default().push_next(&mut external_props);
        // SAFETY: a query of the device's physical device, its structs chained as the extensions say.
        let ok = unsafe {
            self.instance.instance.get_physical_device_image_format_properties2(self.choice.physical, &info, &mut props)
        }
        .is_ok();
        let max = props.image_format_properties.max_extent;
        let memory = external_props.external_memory_properties;
        ok && width as u32 <= max.width
            && height as u32 <= max.height
            && memory.external_memory_features.contains(vk::ExternalMemoryFeatureFlags::IMPORTABLE)
            && memory.compatible_handle_types.contains(handle_type)
    }

    /// The import of `key` taken from the decoder's queue for this frame (once a frame), its planes.
    pub(super) fn use_import(&mut self, key: u64) -> Option<Vec<TextureId>> {
        let frame = self.external.frame;
        let family = self.choice.queue_family;
        let (device, cmd) = (&self.device, self.cmd);
        let e = self.external.entries.get_mut(&key)?;
        e.used = frame;
        let queue = e.queue;
        if !e.acquired {
            e.acquired = true;
            let barriers: Vec<vk::ImageMemoryBarrier> = e
                .images
                .iter()
                .map(|&(image, aspects)| {
                    vk::ImageMemoryBarrier::default()
                        .src_access_mask(vk::AccessFlags::empty())
                        .dst_access_mask(vk::AccessFlags::SHADER_READ)
                        .old_layout(vk::ImageLayout::GENERAL)
                        .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                        .src_queue_family_index(queue)
                        .dst_queue_family_index(family)
                        .image(image)
                        .subresource_range(
                            vk::ImageSubresourceRange::default().aspect_mask(aspects).level_count(1).layer_count(1),
                        )
                })
                .collect();
            // SAFETY: the frame's command buffer records outside passes; the images are alive (the cache's).
            unsafe {
                device.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::TOP_OF_PIPE,
                    vk::PipelineStageFlags::FRAGMENT_SHADER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &barriers,
                )
            };
            self.recorded = true;
        }
        Some(e.planes.clone())
    }

    /// The imports used this frame handed back to their decoders' queues (at the frame's end, before it is
    /// submitted); those unused for long let go of.
    pub(super) fn release_imports(&mut self) {
        let family = self.choice.queue_family;
        let mut barriers = Vec::new();
        for e in self.external.entries.values_mut().filter(|e| e.acquired) {
            e.acquired = false;
            barriers.extend(e.images.iter().map(|&(image, aspects)| {
                vk::ImageMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::SHADER_READ)
                    .dst_access_mask(vk::AccessFlags::empty())
                    .old_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                    .new_layout(vk::ImageLayout::GENERAL)
                    .src_queue_family_index(family)
                    .dst_queue_family_index(e.queue)
                    .image(image)
                    .subresource_range(
                        vk::ImageSubresourceRange::default().aspect_mask(aspects).level_count(1).layer_count(1),
                    )
            }));
        }
        if !barriers.is_empty() {
            // SAFETY: the frame's command buffer records outside passes; the images are alive (the cache's).
            unsafe {
                self.device.cmd_pipeline_barrier(
                    self.cmd,
                    vk::PipelineStageFlags::FRAGMENT_SHADER,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &barriers,
                )
            };
            self.recorded = true;
        }
        let now = self.external.frame;
        let stale: Vec<u64> = self
            .external
            .entries
            .iter()
            .filter(|(_, e)| now.saturating_sub(e.used) > STALE_FRAMES)
            .map(|(k, _)| *k)
            .collect();
        for key in stale {
            self.drop_import(key);
        }
    }

    /// The import of `key` let go of (destroyed once the GPU is done with the frame).
    pub(super) fn drop_import(&mut self, key: u64) {
        let Some(e) = self.external.entries.remove(&key) else { return };
        #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
        Self::forget_cuda_set(&e.cuda);
        for &plane in &e.planes {
            self.external.conversions.remove(&plane);
            if let Some(texture) = self.textures.remove(plane) {
                self.forget_texture(plane);
                self.frames[self.frame_index].deletions.push(Deletion::Texture(texture));
            }
        }
        let images = e.images.into_iter().map(|(image, _)| image).collect();
        self.frames[self.frame_index].deletions.push(Deletion::Import(images, e.memories, e.conversion));
    }

    /// Every import let go of now (the device going: the GPU is idle).
    pub(super) fn drop_all_imports(&mut self) {
        let keys: Vec<u64> = self.external.entries.keys().copied().collect();
        for key in keys {
            self.drop_import(key);
        }
    }

    /// The YCbCr conversions' samplers and layouts destroyed (the device going: after its pipelines).
    pub(super) fn destroy_ycbcr_layouts(&mut self) {
        for (_, l) in self.external.ycbcr_layouts.drain() {
            // SAFETY: the device is idle; nothing made with them is left.
            unsafe {
                self.device.destroy_pipeline_layout(l.pipeline_layout, None);
                self.device.destroy_descriptor_set_layout(l.set_layout, None);
                self.device.destroy_sampler(l.sampler, None);
                self.device.destroy_sampler_ycbcr_conversion(l.conversion, None);
            }
        }
    }

    /// The layouts the pipeline `raw` binds with: a YCbCr conversion's, or the device's own.
    pub(super) fn layouts_of(&self, raw: u64) -> (vk::DescriptorSetLayout, vk::PipelineLayout) {
        self.external
            .pipelines
            .get(&raw)
            .and_then(|key| self.external.ycbcr_layouts.get(key))
            .map_or((self.set_layout, self.pipeline_layout), |l| (l.set_layout, l.pipeline_layout))
    }
    /// An `AHardwareBuffer` frame (Android's decoder's, through an ImageReader) imported where it is
    /// (VK_ANDROID_external_memory_android_hardware_buffer): its memory a dedicated allocation of the buffer's, its
    /// format the driver's — a YCbCr one, often opaque (an "external format") — sampled through a sampler YCbCr
    /// conversion in the YCBCR_IDENTITY model (the sampler reconstructs chroma where it is sited; the matrix, range and
    /// transfer stay video.slang's), one combined texture whose samples are (Cr, Y, Cb), chroma centred on zero (what
    /// that model's full range gives: `VideoColor::ycbcr_to_rgb_converted`).
    #[cfg(target_os = "android")]
    pub(super) fn import_ahb(&mut self, frame: &ExternalImage<'_>, buffer: usize) -> Option<Vec<TextureId>> {
        if !self.external_support.ahb || !self.external_support.ycbcr {
            return None;
        }
        let key = frame.buffer_id.unwrap_or(buffer as u64);
        let shape = (frame.format, frame.width, frame.height, 0);
        if !self.external.entries.get(&key).is_some_and(|e| e.key == shape) {
            self.drop_import(key);
            let imported = self.import_ahb_image(frame, buffer)?;
            self.external.entries.insert(key, imported);
        }
        self.use_import(key)
    }

    #[cfg(target_os = "android")]
    fn import_ahb_image(&mut self, frame: &ExternalImage<'_>, buffer: usize) -> Option<Imported> {
        let ahb_fn = self.external_memory_ahb.as_ref()?;
        let ahb = buffer as *mut vk::AHardwareBuffer;
        let mut format_props = vk::AndroidHardwareBufferFormatPropertiesANDROID::default();
        let mut props = vk::AndroidHardwareBufferPropertiesANDROID::default().push_next(&mut format_props);
        // SAFETY: the buffer is the frame's (referenced while it lives); the properties chained as the extension says.
        unsafe { ahb_fn.get_android_hardware_buffer_properties(ahb, &mut props) }.ok()?;
        let (allocation_size, memory_bits) = (props.allocation_size, props.memory_type_bits);
        let external = format_props.format == vk::Format::UNDEFINED;
        let layout = self.ycbcr_layout(&format_props)?;
        let mut external_format = vk::ExternalFormatANDROID::default().external_format(format_props.external_format);
        let mut external_memory = vk::ExternalMemoryImageCreateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::ANDROID_HARDWARE_BUFFER_ANDROID);
        let mut info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format_props.format)
            .extent(vk::Extent3D { width: frame.width as u32, height: frame.height as u32, depth: 1 })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::SAMPLED)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .push_next(&mut external_memory);
        if external {
            info = info.push_next(&mut external_format);
        }
        // SAFETY: a valid info for the device (the extension enabled), its format the buffer's.
        let image = unsafe { self.device.create_image(&info, None) }.ok()?;
        let memory = self.memory_type(memory_bits).and_then(|type_index| {
            let mut import = vk::ImportAndroidHardwareBufferInfoANDROID::default().buffer(ahb);
            let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
            let alloc = vk::MemoryAllocateInfo::default()
                .allocation_size(allocation_size)
                .memory_type_index(type_index)
                .push_next(&mut import)
                .push_next(&mut dedicated);
            // SAFETY: a valid allocation importing the buffer (Vulkan takes a reference of its own).
            let memory = unsafe { self.device.allocate_memory(&alloc, None) }.ok()?;
            // SAFETY: the memory was imported for this image, bound once.
            if unsafe { self.device.bind_image_memory(image, memory, 0) }.is_err() {
                // SAFETY: nothing uses it.
                unsafe { self.device.free_memory(memory, None) };
                return None;
            }
            Some(memory)
        });
        let view = memory
            .and_then(|_| self.plane_view(image, format_props.format, vk::ImageAspectFlags::COLOR, layout.conversion));
        let (Some(memory), Some(view)) = (memory, view) else {
            // SAFETY: nothing uses them.
            unsafe {
                if let Some(m) = memory {
                    self.device.free_memory(m, None);
                }
                self.device.destroy_image(image, None);
            }
            log(&format!("kompoz: video: an AHardwareBuffer ({:?}) can't be imported", frame.format));
            return None;
        };
        let planes = self.register_planes(vec![(view, Format::Rgba8, frame.width, frame.height)]);
        self.external.conversions.insert(planes[0], layout.key);
        Some(Imported {
            images: vec![(image, vk::ImageAspectFlags::COLOR)],
            memories: vec![memory],
            planes,
            key: (frame.format, frame.width, frame.height, 0),
            used: self.external.frame,
            acquired: false,
            // (the conversion is the device's, kept for every buffer of its format)
            conversion: vk::SamplerYcbcrConversion::null(),
            queue: if self.external_support.foreign_queue {
                vk::QUEUE_FAMILY_FOREIGN_EXT
            } else {
                vk::QUEUE_FAMILY_EXTERNAL
            },
            cuda: Vec::new(),
            holds: 0,
        })
    }

    /// The conversion, immutable sampler and layouts for buffers of `format`'s format (made once, kept with the
    /// device: the pipelines made with them are the renderer's for as long as it lives).
    #[cfg(target_os = "android")]
    fn ycbcr_layout(&mut self, format: &vk::AndroidHardwareBufferFormatPropertiesANDROID<'_>) -> Option<YcbcrLayout> {
        let key = if format.format == vk::Format::UNDEFINED {
            format.external_format
        } else {
            (1 << 63) | format.format.as_raw() as u64
        };
        if let Some(l) = self.external.ycbcr_layouts.get(&key) {
            return Some(*l);
        }
        let linear =
            format.format_features.contains(vk::FormatFeatureFlags::SAMPLED_IMAGE_YCBCR_CONVERSION_LINEAR_FILTER);
        let filter = if linear { vk::Filter::LINEAR } else { vk::Filter::NEAREST };
        let mut external_format = vk::ExternalFormatANDROID::default().external_format(format.external_format);
        let mut info = vk::SamplerYcbcrConversionCreateInfo::default()
            .format(format.format)
            .ycbcr_model(vk::SamplerYcbcrModelConversion::YCBCR_IDENTITY)
            .ycbcr_range(vk::SamplerYcbcrRange::ITU_FULL)
            .components(format.sampler_ycbcr_conversion_components)
            .x_chroma_offset(format.suggested_x_chroma_offset)
            .y_chroma_offset(format.suggested_y_chroma_offset)
            .chroma_filter(filter);
        if format.format == vk::Format::UNDEFINED {
            info = info.push_next(&mut external_format);
        }
        // SAFETY: a valid conversion info (samplerYcbcrConversion enabled: `ycbcr`).
        let conversion = unsafe { self.device.create_sampler_ycbcr_conversion(&info, None) }.ok()?;
        let mut with_conversion = vk::SamplerYcbcrConversionInfo::default().conversion(conversion);
        let sampler_info = vk::SamplerCreateInfo::default()
            .mag_filter(filter)
            .min_filter(filter)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .push_next(&mut with_conversion);
        // SAFETY: a valid sampler of the conversion.
        let sampler = unsafe { self.device.create_sampler(&sampler_info, None) }.ok()?;
        let samplers = [sampler];
        let bindings: Vec<vk::DescriptorSetLayoutBinding> = (0..MAX_TEXTURES as u32)
            .map(|i| {
                let b = vk::DescriptorSetLayoutBinding::default()
                    .binding(i + 1)
                    .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT);
                if i == 0 { b.immutable_samplers(&samplers) } else { b }
            })
            .collect();
        // SAFETY: valid infos; the sampler outlives the layout (both kept with the device).
        let set_layout = unsafe {
            self.device
                .create_descriptor_set_layout(&vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings), None)
        }
        .ok()?;
        let set_layouts = [set_layout];
        let ranges = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
            .size(MAX_UNIFORMS as u32)];
        // SAFETY: as above.
        let pipeline_layout = unsafe {
            self.device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&set_layouts).push_constant_ranges(&ranges),
                None,
            )
        }
        .ok()?;
        let layout = YcbcrLayout { key, conversion, sampler, set_layout, pipeline_layout };
        self.external.ycbcr_layouts.insert(key, layout);
        Some(layout)
    }

    /// The plane views of an imported image as textures (owning neither the image nor its memory: the import does).
    pub(super) fn register_planes(&mut self, views: Vec<(vk::ImageView, Format, i32, i32)>) -> Vec<TextureId> {
        views
            .into_iter()
            .map(|(view, format, w, h)| {
                let id = self.textures.reserve(w, h, format);
                self.textures.fill(VkTexture {
                    id,
                    image: vk::Image::null(), // (the import's: barriers name it there)
                    view,
                    allocation: None,
                    layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                    mip_levels: 1,
                    usage: TextureUsage::SAMPLED,
                    framebuffers: Vec::new(),
                    discarded: false,
                    external: true,
                });
                id
            })
            .collect()
    }

    /// A memory type of `bits` (what the image and the handle both allow), device-local if there is one.
    pub(super) fn memory_type(&self, bits: u32) -> Option<u32> {
        // SAFETY: a query of the device's physical device.
        let props = unsafe { self.instance.instance.get_physical_device_memory_properties(self.choice.physical) };
        let types = &props.memory_types[..props.memory_type_count as usize];
        let fits = |i: usize| bits & (1 << i) != 0;
        (0..types.len())
            .find(|&i| fits(i) && types[i].property_flags.contains(vk::MemoryPropertyFlags::DEVICE_LOCAL))
            .or_else(|| (0..types.len()).find(|&i| fits(i)))
            .map(|i| i as u32)
    }

    /// A view of `image`'s `aspect` as `format`.
    pub(super) fn plane_view(
        &self,
        image: vk::Image,
        format: vk::Format,
        aspect: vk::ImageAspectFlags,
        conversion: vk::SamplerYcbcrConversion,
    ) -> Option<vk::ImageView> {
        let mut with_conversion = vk::SamplerYcbcrConversionInfo::default().conversion(conversion);
        let mut info = vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(format)
            .subresource_range(vk::ImageSubresourceRange::default().aspect_mask(aspect).level_count(1).layer_count(1));
        if conversion != vk::SamplerYcbcrConversion::null() {
            info = info.push_next(&mut with_conversion);
        }
        // SAFETY: the image is the device's, made MUTABLE_FORMAT with this view format listed (or its own format).
        unsafe { self.device.create_image_view(&info, None) }.ok()
    }

    /// The DRM render node (major, minor) of its GPU (VK_EXT_physical_device_drm), if it has one: decoders on that
    /// device are the ones whose dmabufs it reads where they are (a buffer of another GPU's would be read across the
    /// bus, where its driver can at all).
    #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
    pub(super) fn render_node(&self) -> Option<(i64, i64)> {
        // SAFETY: a query of the instance's physical device.
        let available =
            unsafe { self.instance.instance.enumerate_device_extension_properties(self.choice.physical) }.ok()?;
        if !available.iter().any(|e| e.extension_name_as_c_str() == Ok(ash::ext::physical_device_drm::NAME)) {
            return None;
        }
        let mut drm = vk::PhysicalDeviceDrmPropertiesEXT::default();
        let mut props = vk::PhysicalDeviceProperties2::default().push_next(&mut drm);
        // SAFETY: as above; the device has the extension (its properties struct chained).
        unsafe { self.instance.instance.get_physical_device_properties2(self.choice.physical, &mut props) };
        (drm.has_render == vk::TRUE).then_some((drm.render_major, drm.render_minor))
    }

    /// The (fourcc, modifier) pairs of dmabufs it imports (see [`import_dmabuf`](Self::import_dmabuf)): each format's
    /// modifiers the device samples, whole or plane by plane, checked importable at 4K.
    #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
    pub(super) fn importable_dmabufs(&self) -> Vec<(u32, u64)> {
        if !self.external_support.dma_buf {
            return Vec::new();
        }
        let modifiers_of = |format: vk::Format| -> Vec<(u64, u32)> {
            let mut list = vk::DrmFormatModifierPropertiesListEXT::default();
            let mut props = vk::FormatProperties2::default().push_next(&mut list);
            // SAFETY: a query of the device's physical device (first the count, then the list).
            unsafe {
                self.instance.instance.get_physical_device_format_properties2(self.choice.physical, format, &mut props)
            };
            let count = list.drm_format_modifier_count as usize;
            let mut entries = vec![vk::DrmFormatModifierPropertiesEXT::default(); count];
            let mut list =
                vk::DrmFormatModifierPropertiesListEXT::default().drm_format_modifier_properties(&mut entries);
            let mut props = vk::FormatProperties2::default().push_next(&mut list);
            // SAFETY: as above, into a list of the count given.
            unsafe {
                self.instance.instance.get_physical_device_format_properties2(self.choice.physical, format, &mut props)
            };
            entries
                .iter()
                .filter(|e| e.drm_format_modifier_tiling_features.contains(vk::FormatFeatureFlags::SAMPLED_IMAGE))
                .map(|e| (e.drm_format_modifier, e.drm_format_modifier_plane_count))
                .collect()
        };
        let size = (3840, 2160);
        let mut out = Vec::new();
        for format in [
            VideoPixelFormat::Nv12,
            VideoPixelFormat::P010,
            VideoPixelFormat::I420,
            VideoPixelFormat::Bgra8,
            VideoPixelFormat::Rgba8,
            VideoPixelFormat::Rgb10a2,
        ] {
            let (Some((image_format, views)), Some(code)) = (plane_formats(format), fourcc::of(format)) else {
                continue;
            };
            let multi = views.len() > 1;
            let mut list: Vec<vk::Format> = vec![image_format];
            list.extend(views.iter().map(|v| v.0).filter(|f| *f != image_format));
            let flags = if multi { vk::ImageCreateFlags::MUTABLE_FORMAT } else { vk::ImageCreateFlags::empty() };
            let mut modifiers: Vec<u64> = modifiers_of(image_format)
                .into_iter()
                .filter(|&(m, planes)| {
                    planes as usize == views.len() && self.dmabuf_importable(image_format, flags, &list, m, size)
                })
                .map(|(m, _)| m)
                .collect();
            if multi {
                // Plane by plane: a modifier each plane's format takes (one memory plane each).
                let per_plane: Vec<Vec<u64>> = views
                    .iter()
                    .enumerate()
                    .map(|(i, &(view_format, _))| {
                        let plane_size = format.plane_size(i, size.0, size.1);
                        modifiers_of(view_format)
                            .into_iter()
                            .filter(|&(m, planes)| {
                                planes == 1
                                    && self.dmabuf_importable(
                                        view_format,
                                        vk::ImageCreateFlags::empty(),
                                        &[],
                                        m,
                                        plane_size,
                                    )
                            })
                            .map(|(m, _)| m)
                            .collect()
                    })
                    .collect();
                for &m in &per_plane[0] {
                    if per_plane.iter().all(|p| p.contains(&m)) && !modifiers.contains(&m) {
                        modifiers.push(m);
                    }
                }
            }
            out.extend(modifiers.into_iter().map(|m| (code, m)));
        }
        out
    }

    /// Whether an image of `format` with `flags` (and, MUTABLE, viewed as `views`) can be imported from a dmabuf of
    /// `modifier` at `width` × `height` (the device's own word: VkExternalImageFormatProperties).
    #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
    fn dmabuf_importable(
        &self,
        format: vk::Format,
        flags: vk::ImageCreateFlags,
        views: &[vk::Format],
        modifier: u64,
        (width, height): (i32, i32),
    ) -> bool {
        let mut external_info = vk::PhysicalDeviceExternalImageFormatInfo::default()
            .handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
        let mut modifier_info = vk::PhysicalDeviceImageDrmFormatModifierInfoEXT::default()
            .drm_format_modifier(modifier)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        let mut list = vk::ImageFormatListCreateInfo::default().view_formats(views);
        let mut info = vk::PhysicalDeviceImageFormatInfo2::default()
            .format(format)
            .ty(vk::ImageType::TYPE_2D)
            .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
            .usage(vk::ImageUsageFlags::SAMPLED)
            .flags(flags)
            .push_next(&mut external_info)
            .push_next(&mut modifier_info);
        if flags.contains(vk::ImageCreateFlags::MUTABLE_FORMAT) {
            info = info.push_next(&mut list);
        }
        let mut external_props = vk::ExternalImageFormatProperties::default();
        let mut props = vk::ImageFormatProperties2::default().push_next(&mut external_props);
        // SAFETY: a query of the device's physical device, its structs chained as the extensions say.
        let ok = unsafe {
            self.instance.instance.get_physical_device_image_format_properties2(self.choice.physical, &info, &mut props)
        }
        .is_ok();
        let max = props.image_format_properties.max_extent;
        let memory = external_props.external_memory_properties;
        ok && width as u32 <= max.width
            && height as u32 <= max.height
            && memory.external_memory_features.contains(vk::ExternalMemoryFeatureFlags::IMPORTABLE)
            && memory.compatible_handle_types.contains(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT)
    }

    /// An image of `format` over dmabuf planes `planes` (their layouts as given, `modifier`'s), its memory imported
    /// from them (one memory for all — the planes in one buffer —, or one each: `disjoint`), bound; none if the
    /// device refuses it.
    #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
    fn dmabuf_image(
        &self,
        format: vk::Format,
        flags: vk::ImageCreateFlags,
        views: &[vk::Format],
        planes: &[kompoz_graphics::external::DmaBufPlane],
        modifier: u64,
        (width, height): (i32, i32),
    ) -> Option<(vk::Image, Vec<vk::DeviceMemory>)> {
        let disjoint = flags.contains(vk::ImageCreateFlags::DISJOINT);
        let layouts: Vec<vk::SubresourceLayout> = planes
            .iter()
            .map(|p| vk::SubresourceLayout {
                offset: p.offset,
                size: 0,
                row_pitch: p.stride,
                array_pitch: 0,
                depth_pitch: 0,
            })
            .collect();
        let mut explicit = vk::ImageDrmFormatModifierExplicitCreateInfoEXT::default()
            .drm_format_modifier(modifier)
            .plane_layouts(&layouts);
        let mut external =
            vk::ExternalMemoryImageCreateInfo::default().handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
        let mut list = vk::ImageFormatListCreateInfo::default().view_formats(views);
        let mut info = vk::ImageCreateInfo::default()
            .flags(flags)
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(vk::Extent3D { width: width as u32, height: height as u32, depth: 1 })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
            .usage(vk::ImageUsageFlags::SAMPLED)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .push_next(&mut explicit)
            .push_next(&mut external);
        if flags.contains(vk::ImageCreateFlags::MUTABLE_FORMAT) {
            info = info.push_next(&mut list);
        }
        // SAFETY: a valid info for the device, its import support checked (dmabuf_importable).
        let image = unsafe { self.device.create_image(&info, None) }.ok()?;
        let fd_fn = self.external_memory_fd.as_ref()?;
        let plane_aspects =
            [vk::ImageAspectFlags::PLANE_0, vk::ImageAspectFlags::PLANE_1, vk::ImageAspectFlags::PLANE_2];
        let mut memories = Vec::new();
        let mut ok = true;
        for (i, plane) in planes.iter().enumerate().take(if disjoint { planes.len() } else { 1 }) {
            let mut fd_props = vk::MemoryFdPropertiesKHR::default();
            // SAFETY: the descriptor is the frame's, open; the handle type is the extension's.
            let got = unsafe {
                fd_fn.get_memory_fd_properties(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT, plane.fd, &mut fd_props)
            };
            let requirements = if disjoint {
                let mut plane_info = vk::ImagePlaneMemoryRequirementsInfo::default().plane_aspect(plane_aspects[i]);
                let info = vk::ImageMemoryRequirementsInfo2::default().image(image).push_next(&mut plane_info);
                let mut out = vk::MemoryRequirements2::default();
                // SAFETY: the image is disjoint, the aspect one of its planes.
                unsafe { self.device.get_image_memory_requirements2(&info, &mut out) };
                out.memory_requirements
            } else {
                // SAFETY: the image is the device's.
                unsafe { self.device.get_image_memory_requirements(image) }
            };
            let type_index =
                got.ok().and_then(|_| self.memory_type(fd_props.memory_type_bits & requirements.memory_type_bits));
            let (Some(type_index), Some(fd)) = (type_index, unix::duplicate(plane.fd)) else {
                ok = false;
                break;
            };
            let mut import =
                vk::ImportMemoryFdInfoKHR::default().handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT).fd(fd);
            let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
            let mut alloc = vk::MemoryAllocateInfo::default()
                .allocation_size(requirements.size)
                .memory_type_index(type_index)
                .push_next(&mut import);
            if !disjoint {
                alloc = alloc.push_next(&mut dedicated);
            }
            // SAFETY: a valid allocation importing a descriptor it takes ownership of on success.
            match unsafe { self.device.allocate_memory(&alloc, None) } {
                Ok(memory) => memories.push(memory),
                Err(_) => {
                    unix::close_fd(fd);
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            let mut plane_binds: Vec<vk::BindImagePlaneMemoryInfo> = (0..memories.len())
                .map(|i| vk::BindImagePlaneMemoryInfo::default().plane_aspect(plane_aspects[i]))
                .collect();
            let binds: Vec<vk::BindImageMemoryInfo> = memories
                .iter()
                .zip(plane_binds.iter_mut())
                .map(|(&memory, plane)| {
                    let b = vk::BindImageMemoryInfo::default().image(image).memory(memory);
                    if disjoint { b.push_next(plane) } else { b }
                })
                .collect();
            // SAFETY: each memory imported for the image (its plane's, disjoint), bound once.
            ok = unsafe { self.device.bind_image_memory2(&binds) }.is_ok();
        }
        if !ok {
            // SAFETY: nothing uses them yet.
            unsafe {
                for m in memories {
                    self.device.free_memory(m, None);
                }
                self.device.destroy_image(image, None);
            }
            return None;
        }
        Some((image, memories))
    }

    /// A dmabuf frame imported: one multi-planar image of its format with a view per plane where the device can,
    /// else (as many can't import multi-planar dmabufs: NVIDIA's, Intel's linear ones) each plane an image of its
    /// own over the same buffer (R8 / RG8 / R16 / RG16, its offset and pitch, the same modifier); RGB one image.
    #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
    fn import_dmabuf(
        &mut self,
        frame: &ExternalImage<'_>,
        planes: &[kompoz_graphics::external::DmaBufPlane],
        modifier: u64,
    ) -> Option<Imported> {
        let (image_format, views) = plane_formats(frame.format)?;
        if planes.len() != views.len() || modifier == fourcc::MOD_INVALID {
            return None;
        }
        let size = (frame.width, frame.height);
        let first = unix::identity(planes[0].fd);
        let disjoint = planes.iter().skip(1).any(|p| first.is_none() || unix::identity(p.fd) != first);
        let multi = views.len() > 1;
        let plane_aspects =
            [vk::ImageAspectFlags::PLANE_0, vk::ImageAspectFlags::PLANE_1, vk::ImageAspectFlags::PLANE_2];
        let mut images: Vec<(vk::Image, vk::ImageAspectFlags)> = Vec::new();
        let mut memories = Vec::new();
        let mut made: Vec<(vk::ImageView, Format, i32, i32)> = Vec::new();
        let mut list: Vec<vk::Format> = vec![image_format];
        list.extend(views.iter().map(|v| v.0).filter(|f| *f != image_format));
        let mut flags = if multi { vk::ImageCreateFlags::MUTABLE_FORMAT } else { vk::ImageCreateFlags::empty() };
        if disjoint {
            flags |= vk::ImageCreateFlags::DISJOINT;
        }
        let whole = self.dmabuf_importable(image_format, flags, &list, modifier, size);
        if whole && let Some((image, mems)) = self.dmabuf_image(image_format, flags, &list, planes, modifier, size) {
            let aspects = if disjoint {
                plane_aspects[..planes.len()].iter().fold(vk::ImageAspectFlags::empty(), |a, &b| a | b)
            } else {
                vk::ImageAspectFlags::COLOR
            };
            images.push((image, aspects));
            memories.extend(mems);
            for (i, &(view_format, format)) in views.iter().enumerate() {
                let aspect = if multi { plane_aspects[i] } else { vk::ImageAspectFlags::COLOR };
                let (w, h) = frame.format.plane_size(i, frame.width, frame.height);
                if let Some(view) = self.plane_view(image, view_format, aspect, vk::SamplerYcbcrConversion::null()) {
                    made.push((view, format, w, h));
                }
            }
        } else if multi {
            for (i, &(view_format, format)) in views.iter().enumerate() {
                let plane_size = frame.format.plane_size(i, frame.width, frame.height);
                let flags = vk::ImageCreateFlags::empty();
                let image = self
                    .dmabuf_importable(view_format, flags, &[], modifier, plane_size)
                    .then(|| self.dmabuf_image(view_format, flags, &[], &planes[i..=i], modifier, plane_size))
                    .flatten();
                let Some((image, mems)) = image else { break };
                images.push((image, vk::ImageAspectFlags::COLOR));
                memories.extend(mems);
                if let Some(view) =
                    self.plane_view(image, view_format, vk::ImageAspectFlags::COLOR, vk::SamplerYcbcrConversion::null())
                {
                    made.push((view, format, plane_size.0, plane_size.1));
                }
            }
        }
        if made.len() != views.len() {
            log(&format!(
                "kompoz: video: a {}x{} {:?} dmabuf (modifier {modifier:#x}) can't be imported on this device",
                frame.width, frame.height, frame.format
            ));
            // SAFETY: nothing uses them yet.
            unsafe {
                for (view, ..) in made {
                    self.device.destroy_image_view(view, None);
                }
                for (image, _) in images {
                    self.device.destroy_image(image, None);
                }
                for m in memories {
                    self.device.free_memory(m, None);
                }
            }
            return None;
        }
        let planes = self.register_planes(made);
        Some(Imported {
            images,
            memories,
            planes,
            key: (frame.format, frame.width, frame.height, modifier),
            used: self.external.frame,
            acquired: false,
            conversion: vk::SamplerYcbcrConversion::null(),
            queue: if self.external_support.foreign_queue {
                vk::QUEUE_FAMILY_FOREIGN_EXT
            } else {
                vk::QUEUE_FAMILY_EXTERNAL
            },
            cuda: Vec::new(),
            holds: 0,
        })
    }

    /// The decoder's writes to the dmabuf waited for by this frame's submission: its fences as a sync file, imported
    /// as a semaphore (where the kernel and the device can; else the decoder synchronized before handing it over).
    #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
    fn wait_for_dmabuf(&mut self, fd: i32) {
        if !self.external_support.sync_fd {
            return;
        }
        let Some(semaphore_fn) = self.external_semaphore_fd.as_ref() else { return };
        let Some(sync) = unix::export_sync_file(fd) else { return };
        // SAFETY: a plain binary semaphore of the device's.
        let Ok(semaphore) = (unsafe { self.device.create_semaphore(&vk::SemaphoreCreateInfo::default(), None) }) else {
            unix::close_fd(sync);
            return;
        };
        let info = vk::ImportSemaphoreFdInfoKHR::default()
            .semaphore(semaphore)
            .flags(vk::SemaphoreImportFlags::TEMPORARY)
            .handle_type(vk::ExternalSemaphoreHandleTypeFlags::SYNC_FD)
            .fd(sync);
        // SAFETY: the semaphore is unsignaled and unused; a sync fd is imported temporarily, its ownership taken.
        if unsafe { semaphore_fn.import_semaphore_fd(&info) }.is_err() {
            unix::close_fd(sync);
            // SAFETY: never used.
            unsafe { self.device.destroy_semaphore(semaphore, None) };
            return;
        }
        self.external.waits.push(semaphore);
    }
}
