//! (stage 18) Buffers of another API's drawn into as render targets ([`ExternalTarget`]): a native video layer's —
//! an Android `AHardwareBuffer` its `ASurfaceControl` shows (VK_ANDROID_external_memory_android_hardware_buffer), a
//! shared Direct3D 11 texture copied into a DirectComposition swapchain (VK_KHR_external_memory_win32). Imported
//! once each (a pool's buffers come back), handed back to their API after each frame drawn into them (a queue family
//! ownership release), let go of when forgotten.

use super::VulkanDevice;
use super::texture::{VkTexture, color_range};
use crate::device::{ExternalTarget, Format, TextureId, TextureUsage};
use ash::vk;

/// The targets imported: their textures, images and memories.
#[derive(Default)]
pub(super) struct ExternalTargets {
    pub imported: Vec<(TextureId, vk::Image, vk::DeviceMemory)>,
}

impl VulkanDevice {
    /// `target` imported as a render target `w` × `h` of `format` (none where the device can't).
    pub(super) fn import_external_target(
        &mut self,
        target: ExternalTarget,
        w: i32,
        h: i32,
        format: Format,
    ) -> Option<TextureId> {
        let made = match target {
            ExternalTarget::D3D11(handle) => self.import_d3d11_target(handle, w, h, format),
            ExternalTarget::HardwareBuffer(buffer) => self.import_ahb_target(buffer, w, h, format),
        }?;
        self.external_targets.imported.push(made);
        Some(made.0)
    }

    /// An imported target let go of (the device idle first: nothing draws into it any more).
    pub(super) fn forget_external_target(&mut self, id: TextureId) {
        let Some(i) = self.external_targets.imported.iter().position(|t| t.0 == id) else { return };
        let (id, image, memory) = self.external_targets.imported.swap_remove(i);
        // SAFETY: waits for the device: nothing uses the target afterwards.
        unsafe {
            let _ = self.device.device_wait_idle();
        }
        if let Some(texture) = self.textures.remove(id) {
            self.forget_texture(id);
            self.destroy_texture(texture);
        }
        // SAFETY: imported here; the device is idle and its view is gone.
        unsafe {
            self.device.destroy_image(image, None);
            self.device.free_memory(memory, None);
        }
    }

    /// Every imported target let go of (the device going).
    pub(super) fn forget_external_targets(&mut self) {
        while let Some(&(id, _, _)) = self.external_targets.imported.first() {
            self.forget_external_target(id);
        }
    }

    /// What was drawn into an imported target handed to its API: its writes made available, the image released to
    /// the foreign (or external) queue family. Outside passes, before the frame is submitted.
    pub(super) fn release_external_target(&mut self, id: TextureId) {
        if !self.external_targets.imported.iter().any(|t| t.0 == id) {
            return;
        }
        let queue =
            if self.external_support.foreign_queue { vk::QUEUE_FAMILY_FOREIGN_EXT } else { vk::QUEUE_FAMILY_EXTERNAL };
        let family = self.choice.queue_family;
        let cmd = self.cmd;
        let Some(t) = self.textures.get_mut(id) else { return };
        let barrier = vk::ImageMemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::empty())
            .old_layout(t.layout)
            .new_layout(vk::ImageLayout::GENERAL)
            .src_queue_family_index(family)
            .dst_queue_family_index(queue)
            .image(t.image)
            .subresource_range(color_range(0, 1));
        // (drawn into whole each time: what it held isn't kept)
        t.layout = vk::ImageLayout::UNDEFINED;
        // SAFETY: the frame's command buffer records outside passes; the image is the target's.
        unsafe {
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[barrier],
            )
        };
    }

    /// An image of `vk_format` bound to imported memory registered as a render target's texture.
    #[cfg_attr(not(any(windows, target_os = "android")), allow(dead_code))]
    fn register_target(
        &mut self,
        image: vk::Image,
        memory: vk::DeviceMemory,
        vk_format: vk::Format,
        w: i32,
        h: i32,
        format: Format,
    ) -> (TextureId, vk::Image, vk::DeviceMemory) {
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
        (id, image, memory)
    }

    /// A shared Direct3D 11 texture (its NT handle) imported as a render target.
    #[cfg(windows)]
    pub(super) fn import_d3d11_target(
        &mut self,
        handle: usize,
        w: i32,
        h: i32,
        format: Format,
    ) -> Option<(TextureId, vk::Image, vk::DeviceMemory)> {
        let win32 = self.external_memory_win32.as_ref()?;
        let handle_type = vk::ExternalMemoryHandleTypeFlags::D3D11_TEXTURE;
        let vk_format = super::texture::vk_format(format);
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
        // SAFETY: the handle is a shared texture's, open while its owner keeps it.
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
            // SAFETY: a valid allocation importing the texture's memory (an NT handle: not taken, its owner's).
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
        Some(self.register_target(image, memory, vk_format, w, h, format))
    }

    #[cfg(not(windows))]
    pub(super) fn import_d3d11_target(
        &mut self,
        _handle: usize,
        _w: i32,
        _h: i32,
        _format: Format,
    ) -> Option<(TextureId, vk::Image, vk::DeviceMemory)> {
        None
    }

    /// An `AHardwareBuffer` of a color format Vulkan names (allocated for GPU color output) imported as a render
    /// target.
    #[cfg(target_os = "android")]
    fn import_ahb_target(
        &mut self,
        buffer: usize,
        w: i32,
        h: i32,
        format: Format,
    ) -> Option<(TextureId, vk::Image, vk::DeviceMemory)> {
        let ahb_fn = self.external_memory_ahb.as_ref()?;
        let ahb = buffer as *mut vk::AHardwareBuffer;
        let mut format_props = vk::AndroidHardwareBufferFormatPropertiesANDROID::default();
        let mut props = vk::AndroidHardwareBufferPropertiesANDROID::default().push_next(&mut format_props);
        // SAFETY: the buffer is the caller's (referenced while imported); the properties chained as the extension says.
        unsafe { ahb_fn.get_android_hardware_buffer_properties(ahb, &mut props) }.ok()?;
        let (allocation_size, memory_bits) = (props.allocation_size, props.memory_type_bits);
        let vk_format = format_props.format;
        if vk_format == vk::Format::UNDEFINED {
            return None;
        }
        let mut external = vk::ExternalMemoryImageCreateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::ANDROID_HARDWARE_BUFFER_ANDROID);
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(vk_format)
            .extent(vk::Extent3D { width: w as u32, height: h as u32, depth: 1 })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .push_next(&mut external);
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
        let Some(memory) = memory else {
            // SAFETY: nothing uses it.
            unsafe { self.device.destroy_image(image, None) };
            return None;
        };
        Some(self.register_target(image, memory, vk_format, w, h, format))
    }

    #[cfg(not(target_os = "android"))]
    fn import_ahb_target(
        &mut self,
        _buffer: usize,
        _w: i32,
        _h: i32,
        _format: Format,
    ) -> Option<(TextureId, vk::Image, vk::DeviceMemory)> {
        None
    }
}
