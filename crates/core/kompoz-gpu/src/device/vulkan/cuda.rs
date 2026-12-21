//! (stage 20) Frames in a CUDA device's memory (NVIDIA's decoders': `ExternalBuffer::Cuda`), which CUDA can't hand to
//! another API as they are: the device makes images of its own, one per plane (R8 / RG8, R16 / RG16), each in memory
//! of its own exported as an opaque file descriptor (VK_KHR_external_memory_fd), which the frame's producer imports
//! into CUDA (`cuImportExternalMemory`, an array of the image's) and copies the frame's planes into — one copy inside
//! the GPU, nothing through the CPU (NVIDIA's decoders themselves give frames in memory otherwise: a copy across the
//! bus out, another in). mpv's CUDA interop with Vulkan works so.
//!
//! The images are kept in a few sets per frame size and format, each taken in turn: a set the GPU may still be
//! reading (used by one of the frames in flight) is never written. A frame drawn again (a paused video) is drawn from
//! the set it was copied into. Between CUDA's writes and the frames' reads each image goes from the external queue
//! (CUDA's) to the device's and back as the other imports do; CUDA's copy is done (waited for) before the frame that
//! reads it is submitted, and a set is written only once the frames that read it are done (their fences waited for).
//! The libraries' own code — the CUDA driver API, loaded at run time — is the producer's (kompoz-media), not the
//! core's.

use super::VulkanDevice;
use super::external::{Imported, STALE_FRAMES, unix};
use super::frame::FRAMES_IN_FLIGHT;
use crate::device::{Format, TextureId, log};
use ash::vk;
use kompoz_graphics::external::{CudaFrame, CudaTarget, ExternalImage, PlanarFormat, next_cuda_id};

/// How many image sets of one size and format are kept at most (the frames in flight, and a few more for several
/// videos of one size drawn at once).
const MAX_SETS: usize = FRAMES_IN_FLIGHT + 6;

/// What marks a set's key (`Imported::key`'s last part, a dmabuf's modifier for the others).
const CUDA_SET: u64 = u64::MAX - 0xC0DA;

/// The NVIDIA's PCI vendor ID (CUDA's devices are its GPUs).
const NVIDIA: u32 = 0x10de;

/// A format's planes as images CUDA writes: each one's format (Vulkan's and the device's), its channels and the
/// bytes of a channel; none for a format no NVIDIA decoder gives.
fn planes_of(format: PlanarFormat) -> Option<&'static [(vk::Format, Format, u32, u32)]> {
    use vk::Format as F;
    const NV12: &[(F, Format, u32, u32)] = &[(F::R8_UNORM, Format::R8, 1, 1), (F::R8G8_UNORM, Format::Rg8, 2, 1)];
    const P016: &[(F, Format, u32, u32)] = &[(F::R16_UNORM, Format::R16, 1, 2), (F::R16G16_UNORM, Format::Rg16, 2, 2)];
    const THREE: &[(F, Format, u32, u32)] =
        &[(F::R8_UNORM, Format::R8, 1, 1), (F::R8_UNORM, Format::R8, 1, 1), (F::R8_UNORM, Format::R8, 1, 1)];
    Some(match format {
        PlanarFormat::Nv12 => NV12,
        PlanarFormat::P010 | PlanarFormat::P012 | PlanarFormat::P016 => P016,
        PlanarFormat::I420 | PlanarFormat::I444 => THREE,
        _ => return None,
    })
}

impl VulkanDevice {
    /// Its GPU's UUID where it exports images to CUDA: an NVIDIA GPU (none other has CUDA — asking another's driver
    /// would wake the NVIDIA GPU of a laptop for nothing) whose images of every plane format can be exported as
    /// opaque file descriptors.
    pub(super) fn cuda_uuid(&self) -> Option<[u8; 16]> {
        if !self.external_support.opaque_fd || self.choice.properties.vendor_id != NVIDIA {
            return None;
        }
        let exportable =
            [vk::Format::R8_UNORM, vk::Format::R8G8_UNORM, vk::Format::R16_UNORM, vk::Format::R16G16_UNORM]
                .into_iter()
                .all(|f| self.exportable(f).is_some());
        if !exportable {
            return None;
        }
        let mut id = vk::PhysicalDeviceIDProperties::default();
        let mut props = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
        // SAFETY: a query of the instance's physical device (Vulkan 1.1: core).
        unsafe { self.instance.instance.get_physical_device_properties2(self.choice.physical, &mut props) };
        Some(id.device_uuid)
    }

    /// Whether a sampled image of `format` can be exported as an opaque file descriptor (the device's own word:
    /// VkExternalImageFormatProperties), and whether it must then be in memory of its own (a dedicated allocation,
    /// what this module always makes).
    fn exportable(&self, format: vk::Format) -> Option<bool> {
        let handle_type = vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD;
        let mut external_info = vk::PhysicalDeviceExternalImageFormatInfo::default().handle_type(handle_type);
        let info = vk::PhysicalDeviceImageFormatInfo2::default()
            .format(format)
            .ty(vk::ImageType::TYPE_2D)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST)
            .push_next(&mut external_info);
        let mut external_props = vk::ExternalImageFormatProperties::default();
        let mut props = vk::ImageFormatProperties2::default().push_next(&mut external_props);
        // SAFETY: a query of the device's physical device, its structs chained as the extension says.
        unsafe {
            self.instance.instance.get_physical_device_image_format_properties2(self.choice.physical, &info, &mut props)
        }
        .ok()?;
        let memory = external_props.external_memory_properties;
        (memory.external_memory_features.contains(vk::ExternalMemoryFeatureFlags::EXPORTABLE)
            && memory.compatible_handle_types.contains(handle_type))
        .then(|| memory.external_memory_features.contains(vk::ExternalMemoryFeatureFlags::DEDICATED_ONLY))
    }

    /// The textures of a frame in CUDA's memory, usable in this frame: copied by its producer into a set of images
    /// no frame in flight reads (made where there is none), or drawn from the set it was copied into before.
    pub(super) fn import_cuda(&mut self, frame: &ExternalImage<'_>, cuda: &dyn CudaFrame) -> Option<Vec<TextureId>> {
        if !self.external_support.opaque_fd || frame.width <= 0 || frame.height <= 0 {
            return None;
        }
        let shape = (frame.format, frame.width, frame.height, CUDA_SET);
        let id = cuda.id();
        let now = self.external.frame;
        let (mut held, mut free, mut count) = (None, None::<(u64, u64)>, 0);
        for (&key, e) in self.external.entries.iter().filter(|(_, e)| e.key == shape && !e.cuda.is_empty()) {
            count += 1;
            if e.holds == id {
                held = Some(key);
            } else if !e.acquired
                && now.saturating_sub(e.used) >= FRAMES_IN_FLIGHT as u64
                && free.is_none_or(|(_, used)| e.used < used)
            {
                free = Some((key, e.used));
            }
        }
        if let Some(key) = held {
            return self.use_import(key);
        }
        let key = match free {
            Some((key, _)) => key,
            None if count < MAX_SETS => {
                let made = self.make_cuda_set(frame)?;
                let key = CUDA_SET ^ made.cuda[0].id.rotate_left(17);
                self.external.entries.insert(key, made);
                key
            }
            None => {
                log("kompoz: video: every image set for CUDA's frames is in use: the frame read back");
                return None;
            }
        };
        let e = self.external.entries.get_mut(&key)?;
        // (whatever it held is overwritten now)
        e.holds = 0;
        if !cuda.copy_into(&e.cuda) {
            return None;
        }
        e.holds = id;
        self.use_import(key)
    }

    /// A set of images for `frame`'s planes, each in memory of its own exported to CUDA, handed to the external
    /// queue in the GENERAL layout (done before it returns: CUDA writes them next, at once).
    fn make_cuda_set(&mut self, frame: &ExternalImage<'_>) -> Option<Imported> {
        let planes = planes_of(frame.format)?;
        let device_uuid = self.cuda_uuid()?;
        let fd_fn = self.external_memory_fd.clone()?;
        let handle_type = vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD;
        let mut images: Vec<(vk::Image, vk::ImageAspectFlags)> = Vec::new();
        let mut memories = Vec::new();
        let mut views = Vec::new();
        let mut targets: Vec<CudaTarget> = Vec::new();
        let mut failed = false;
        for (i, &(vk_format, format, channels, channel_bytes)) in planes.iter().enumerate() {
            let (w, h) = frame.format.plane_size(i, frame.width, frame.height);
            if self.exportable(vk_format).is_none() {
                failed = true;
                break;
            }
            let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(handle_type);
            let info = vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(vk_format)
                .extent(vk::Extent3D { width: w as u32, height: h as u32, depth: 1 })
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST)
                .sharing_mode(vk::SharingMode::EXCLUSIVE)
                .initial_layout(vk::ImageLayout::UNDEFINED)
                .push_next(&mut external);
            // SAFETY: a valid info for the device (an exportable format: checked).
            let Ok(image) = (unsafe { self.device.create_image(&info, None) }) else {
                failed = true;
                break;
            };
            images.push((image, vk::ImageAspectFlags::COLOR));
            // SAFETY: the image is the device's.
            let requirements = unsafe { self.device.get_image_memory_requirements(image) };
            let Some(type_index) = self.memory_type(requirements.memory_type_bits) else {
                failed = true;
                break;
            };
            let mut export = vk::ExportMemoryAllocateInfo::default().handle_types(handle_type);
            let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
            let alloc = vk::MemoryAllocateInfo::default()
                .allocation_size(requirements.size)
                .memory_type_index(type_index)
                .push_next(&mut export)
                .push_next(&mut dedicated);
            // SAFETY: a valid allocation for the image (exportable as the extension says), freed with the set.
            let Ok(memory) = (unsafe { self.device.allocate_memory(&alloc, None) }) else {
                failed = true;
                break;
            };
            memories.push(memory);
            // SAFETY: the memory was allocated for this image, bound once.
            if unsafe { self.device.bind_image_memory(image, memory, 0) }.is_err() {
                failed = true;
                break;
            }
            let get = vk::MemoryGetFdInfoKHR::default().memory(memory).handle_type(handle_type);
            // SAFETY: the memory was allocated exportable as this handle type; the descriptor is ours (closed with
            // the set).
            let Ok(fd) = (unsafe { fd_fn.get_memory_fd(&get) }) else {
                failed = true;
                break;
            };
            targets.push(CudaTarget {
                id: next_cuda_id(),
                device_uuid,
                fd,
                size: requirements.size,
                dedicated: true,
                width: w as u32,
                height: h as u32,
                channels,
                channel_bytes,
            });
            match self.plane_view(image, vk_format, vk::ImageAspectFlags::COLOR, vk::SamplerYcbcrConversion::null()) {
                Some(view) => views.push((view, format, w, h)),
                None => {
                    failed = true;
                    break;
                }
            }
        }
        if failed || !self.hand_to_cuda(&images) {
            // SAFETY: nothing uses them (never submitted, or the submission waited for).
            unsafe {
                for (view, ..) in views {
                    self.device.destroy_image_view(view, None);
                }
                for (image, _) in images {
                    self.device.destroy_image(image, None);
                }
                for memory in memories {
                    self.device.free_memory(memory, None);
                }
            }
            for t in targets {
                unix::close_fd(t.fd);
            }
            log(&format!(
                "kompoz: video: no images for CUDA's {}x{} {:?} frames here: they are read back",
                frame.width, frame.height, frame.format
            ));
            return None;
        }
        let planes = self.register_planes(views);
        Some(Imported {
            images,
            memories,
            planes,
            key: (frame.format, frame.width, frame.height, CUDA_SET),
            used: self.external.frame,
            acquired: false,
            conversion: vk::SamplerYcbcrConversion::null(),
            queue: vk::QUEUE_FAMILY_EXTERNAL,
            cuda: targets,
            holds: 0,
        })
    }

    /// `images` (new) made GENERAL and handed to the external queue (CUDA's), now: a submission of its own, waited
    /// for (once per set made).
    fn hand_to_cuda(&mut self, images: &[(vk::Image, vk::ImageAspectFlags)]) -> bool {
        let pool_info = vk::CommandPoolCreateInfo::default()
            .flags(vk::CommandPoolCreateFlags::TRANSIENT)
            .queue_family_index(self.choice.queue_family);
        // SAFETY: a pool of the device's queue family, destroyed below.
        let Ok(pool) = (unsafe { self.device.create_command_pool(&pool_info, None) }) else { return false };
        let alloc = vk::CommandBufferAllocateInfo::default()
            .command_pool(pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let family = self.choice.queue_family;
        // SAFETY: the buffer is recorded, submitted and waited for here; the pool, fence and buffer go after; the
        // images are the device's, never used before.
        unsafe {
            let done = (|| {
                let cmd = *self.device.allocate_command_buffers(&alloc).ok()?.first()?;
                let begin = vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
                self.device.begin_command_buffer(cmd, &begin).ok()?;
                let barriers: Vec<vk::ImageMemoryBarrier> = images
                    .iter()
                    .map(|&(image, aspects)| {
                        vk::ImageMemoryBarrier::default()
                            .src_access_mask(vk::AccessFlags::empty())
                            .dst_access_mask(vk::AccessFlags::empty())
                            .old_layout(vk::ImageLayout::UNDEFINED)
                            .new_layout(vk::ImageLayout::GENERAL)
                            .src_queue_family_index(family)
                            .dst_queue_family_index(vk::QUEUE_FAMILY_EXTERNAL)
                            .image(image)
                            .subresource_range(
                                vk::ImageSubresourceRange::default().aspect_mask(aspects).level_count(1).layer_count(1),
                            )
                    })
                    .collect();
                self.device.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::TOP_OF_PIPE,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &barriers,
                );
                self.device.end_command_buffer(cmd).ok()?;
                let fence = self.device.create_fence(&vk::FenceCreateInfo::default(), None).ok()?;
                let buffers = [cmd];
                let submitted = self
                    .device
                    .queue_submit(self.queue, &[vk::SubmitInfo::default().command_buffers(&buffers)], fence)
                    .is_ok()
                    && self.device.wait_for_fences(&[fence], true, u64::MAX).is_ok();
                self.device.destroy_fence(fence, None);
                submitted.then_some(())
            })();
            self.device.destroy_command_pool(pool, None);
            done.is_some()
        }
    }

    /// A set's images exported to CUDA let go of: their producer's imports (told), their descriptors.
    pub(super) fn forget_cuda_set(targets: &[CudaTarget]) {
        for t in targets {
            kompoz_graphics::external::forget_cuda_target(t.id);
            unix::close_fd(t.fd);
        }
    }
}

// (sets unused for STALE_FRAMES are let go of with the other imports: external.rs's release_imports)
const _: () = assert!(STALE_FRAMES > FRAMES_IN_FLIGHT as u64);
