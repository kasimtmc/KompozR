//! (stage 17 V7) A window's frames shown by a [`FrameSink`](crate::device::FrameSink) instead of its swapchain while
//! the sink says so (Windows' DirectComposition while a native layer is under the content: the UI a premultiplied
//! visual over the video's). Each frame is drawn into a target of the device's — a texture the sink shares with it
//! (a Direct3D 11 texture on the same adapter, imported where it is: VK_KHR_external_memory_win32) or one of the
//! device's own read back —, the GPU waited for, then handed to the sink; the kept frame is copied into it whole
//! (its age always 0).

use super::VulkanDevice;
#[cfg(windows)]
use super::texture::VkTexture;
use super::texture::color_range;
use crate::device::{Format, IRect, TextureId, TextureUsage, log};
use ash::vk;

/// The sink's targets and what was drawn into them.
#[derive(Default)]
pub(super) struct SinkTargets {
    /// The device's own (read back) or shared textures (imported: their images and memory the device's to let go
    /// of).
    pub targets: Vec<TextureId>,
    pub imported: Vec<(vk::Image, vk::DeviceMemory)>,
    pub size: (i32, i32),
    pub format: Option<Format>,
    pub index: usize,
    /// A target was handed out for this frame.
    pub acquired: bool,
    /// Frames went to the sink since the swapchain last presented.
    pub showing: bool,
}

impl VulkanDevice {
    /// Whether frames go to the sink now.
    pub(super) fn sinking(&mut self) -> bool {
        self.sink.as_mut().is_some_and(|s| s.active())
    }

    /// The target this frame is drawn into (made again at the drawable's size).
    pub(super) fn acquire_sink(&mut self) -> Option<TextureId> {
        if self.sink_targets.acquired {
            return self.sink_targets.targets.get(self.sink_targets.index).copied();
        }
        let (w, h) = self.drawable_size.as_ref().map_or((0, 0), |size| size());
        if w <= 0 || h <= 0 {
            return None;
        }
        let format = self.swapchain.format;
        let format = if matches!(format, Format::Bgra8 | Format::Rgba8) { format } else { Format::Bgra8 };
        let s = &self.sink_targets;
        if s.size != (w, h) || s.format != Some(format) || s.targets.is_empty() {
            self.make_sink_targets(w, h, format);
        }
        let s = &mut self.sink_targets;
        if s.targets.is_empty() {
            return None;
        }
        s.index = (s.index + 1) % s.targets.len();
        s.acquired = true;
        let id = s.targets[s.index];
        if let Some(t) = self.textures.get_mut(id) {
            // (What it held isn't kept: the kept frame is copied into it whole.)
            t.layout = vk::ImageLayout::UNDEFINED;
        }
        Some(id)
    }

    /// The sink's targets let go of (the device idle).
    pub(super) fn destroy_sink_targets(&mut self) {
        if self.sink_targets.targets.is_empty() {
            return;
        }
        // SAFETY: waits for the device: nothing uses the targets afterwards.
        unsafe {
            let _ = self.device.device_wait_idle();
        }
        for id in std::mem::take(&mut self.sink_targets.targets) {
            if let Some(texture) = self.textures.remove(id) {
                self.forget_texture(id);
                self.destroy_texture(texture);
            }
        }
        for (image, memory) in std::mem::take(&mut self.sink_targets.imported) {
            // SAFETY: imported here; the device is idle and their views are gone.
            unsafe {
                self.device.destroy_image(image, None);
                self.device.free_memory(memory, None);
            }
        }
        self.sink_targets.size = (0, 0);
    }

    /// Targets for frames `w` × `h`: the sink's shared textures imported where the device can, else one of its own.
    fn make_sink_targets(&mut self, w: i32, h: i32, format: Format) {
        self.destroy_sink_targets();
        self.sink_targets.size = (w, h);
        self.sink_targets.format = Some(format);
        let luid = self.sink_luid();
        let bgra = format == Format::Bgra8;
        let handles = self.sink.as_mut().map(|s| s.shared_targets(luid, w, h, bgra)).unwrap_or_default();
        let mut imported = Vec::new();
        for &handle in &handles {
            match self.import_sink_target(handle, w, h, format) {
                Some(made) => imported.push(made),
                None => break,
            }
        }
        if !handles.is_empty() && imported.len() == handles.len() {
            for (id, image, memory) in imported {
                self.sink_targets.targets.push(id);
                self.sink_targets.imported.push((image, memory));
            }
            return;
        }
        if !handles.is_empty() {
            log("kompoz: GPU: the window's shared textures can't be drawn into: its frames read back");
            for (id, image, memory) in imported {
                self.sink_targets.targets.push(id);
                self.sink_targets.imported.push((image, memory));
            }
            self.destroy_sink_targets();
            self.sink_targets.size = (w, h);
            self.sink_targets.format = Some(format);
            if let Some(s) = self.sink.as_mut() {
                s.shared_targets(None, w, h, bgra);
            }
        }
        if let Some(id) = self.make_texture(w, h, format, TextureUsage::RENDER_TARGET | TextureUsage::SAMPLED) {
            self.sink_targets.targets.push(id);
        }
    }

    /// The renderer's adapter's LUID, where its textures can be shared with Direct3D 11.
    fn sink_luid(&self) -> Option<[u8; 8]> {
        #[cfg(windows)]
        return self.adapter_luid().filter(|_| self.external_memory_win32.is_some());
        #[cfg(not(windows))]
        None
    }

    /// A shared Direct3D 11 texture (its NT handle) imported as a render target.
    #[cfg(windows)]
    fn import_sink_target(
        &mut self,
        handle: usize,
        w: i32,
        h: i32,
        format: Format,
    ) -> Option<(TextureId, vk::Image, vk::DeviceMemory)> {
        let win32 = self.external_memory_win32.as_ref()?;
        let handle_type = vk::ExternalMemoryHandleTypeFlags::D3D11_TEXTURE;
        let vk_format = if format == Format::Bgra8 { vk::Format::B8G8R8A8_UNORM } else { vk::Format::R8G8B8A8_UNORM };
        let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(handle_type);
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(vk_format)
            .extent(vk::Extent3D { width: w as u32, height: h as u32, depth: 1 })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(
                vk::ImageUsageFlags::COLOR_ATTACHMENT
                    | vk::ImageUsageFlags::SAMPLED
                    | vk::ImageUsageFlags::TRANSFER_SRC
                    | vk::ImageUsageFlags::TRANSFER_DST,
            )
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .push_next(&mut external);
        // SAFETY: a valid info for the device (VK_KHR_external_memory_win32 enabled).
        let image = unsafe { self.device.create_image(&info, None) }.ok()?;
        let mut handle_props = vk::MemoryWin32HandlePropertiesKHR::default();
        // SAFETY: the handle is the sink's shared texture's, open while the sink keeps its textures.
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
            // SAFETY: a valid allocation importing the texture's memory (an NT handle: not taken, the sink's).
            let memory = unsafe { self.device.allocate_memory(&alloc, None) }.ok()?;
            // SAFETY: the memory was imported for this image, bound once.
            if unsafe { self.device.bind_image_memory(image, memory, 0) }.is_err() {
                // SAFETY: nothing uses it.
                unsafe { self.device.free_memory(memory, None) };
                return None;
            }
            Some(memory)
        });
        let Some(memory) = memory else {
            // SAFETY: nothing uses it.
            unsafe { self.device.destroy_image(image, None) };
            return None;
        };
        let view = self.make_view(image, vk_format, 1);
        let id = self.textures.reserve(w, h, format);
        self.textures.fill(VkTexture {
            id,
            image,
            view,
            allocation: None,
            layout: vk::ImageLayout::UNDEFINED,
            mip_levels: 1,
            usage: TextureUsage::RENDER_TARGET | TextureUsage::SAMPLED,
            framebuffers: Vec::new(),
            discarded: false,
            external: true,
        });
        Some((id, image, memory))
    }

    #[cfg(not(windows))]
    fn import_sink_target(
        &mut self,
        _handle: usize,
        _w: i32,
        _h: i32,
        _format: Format,
    ) -> Option<(TextureId, vk::Image, vk::DeviceMemory)> {
        None
    }

    /// The frame drawn into the sink's target: submitted (signaling `fence`), the GPU waited for, and handed to the
    /// sink — a shared texture's index (released to the sink's API first), or its pixels read back.
    pub(super) fn end_sink_frame(&mut self, fence: vk::Fence, present: bool) {
        self.sink_targets.acquired = false;
        let index = self.sink_targets.index;
        let Some(&id) = self.sink_targets.targets.get(index) else {
            self.submit(fence, false);
            return;
        };
        let shared = !self.sink_targets.imported.is_empty();
        let (w, h) = (id.width(), id.height());
        let pixels = (present && !shared).then(|| self.read_texels(id, IRect::new(0, 0, w, h)));
        if shared && let Some(t) = self.textures.get_mut(id) {
            // (Handed to Direct3D: its writes made available, the image in the general layout, the external queue's.)
            let barrier = vk::ImageMemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::empty())
                .old_layout(t.layout)
                .new_layout(vk::ImageLayout::GENERAL)
                .src_queue_family_index(self.choice.queue_family)
                .dst_queue_family_index(vk::QUEUE_FAMILY_EXTERNAL)
                .image(t.image)
                .subresource_range(color_range(0, 1));
            // SAFETY: the frame's command buffer records outside passes; the image is the target's.
            unsafe {
                self.device.cmd_pipeline_barrier(
                    self.cmd,
                    vk::PipelineStageFlags::ALL_COMMANDS,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[barrier],
                )
            };
            t.layout = vk::ImageLayout::UNDEFINED;
        }
        self.submit(fence, false);
        if !present {
            return;
        }
        if shared {
            // SAFETY: the fence was submitted with the frame just now.
            unsafe {
                let _ = self.device.wait_for_fences(&[fence], true, u64::MAX);
            }
        }
        self.sink_targets.showing = true;
        if let Some(sink) = self.sink.as_mut() {
            match pixels {
                // (Read back as RGBA, whatever the target's order.)
                Some(pixels) => sink.show_pixels(w, h, &pixels),
                None => sink.show_shared(index),
            }
        }
    }

    /// The swapchain presented again: the sink lets go of what it showed, the targets go.
    pub(super) fn swapchain_shown(&mut self) {
        if std::mem::take(&mut self.sink_targets.showing) {
            if let Some(sink) = self.sink.as_mut() {
                sink.swapchain_presented();
            }
        }
    }
}
