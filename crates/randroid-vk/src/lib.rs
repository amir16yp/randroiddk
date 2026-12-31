//! Vulkan on a randroid window: instance, device, swapchain and frame pacing.
//! Drawing uses [`ash`] directly.
#![cfg(target_os = "android")]

pub use ash;

use ash::{khr, vk};
use randroid::{App, Attachment, NativeWindow};
use std::{sync::Arc, thread, time::Duration};

/// The one swapchain format used, which every Android device supports.
const FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;

struct Core {
    _entry: ash::Entry,
    instance: ash::Instance,
    physical: vk::PhysicalDevice,
    device: ash::Device,
    queue: vk::Queue,
    surfaces: khr::surface::Instance,
    android: khr::android_surface::Instance,
    swapchains: khr::swapchain::Device,
    render_pass: vk::RenderPass,
    pool: vk::CommandPool,
    command: vk::CommandBuffer,
    fence: vk::Fence,
    acquired: vk::Semaphore,
}

impl Drop for Core {
    fn drop(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            self.device.destroy_semaphore(self.acquired, None);
            self.device.destroy_fence(self.fence, None);
            self.device.destroy_command_pool(self.pool, None);
            self.device.destroy_render_pass(self.render_pass, None);
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

struct Image {
    view: vk::ImageView,
    framebuffer: vk::Framebuffer,
    rendered: vk::Semaphore,
}

/// The surface and swapchain, stored with the window so both die together.
struct Swapchain {
    core: Arc<Core>,
    surface: vk::SurfaceKHR,
    handle: vk::SwapchainKHR,
    extent: vk::Extent2D,
    images: Vec<Image>,
}

impl Drop for Swapchain {
    fn drop(&mut self) {
        let device = &self.core.device;
        unsafe {
            let _ = device.device_wait_idle();
            for image in &self.images {
                device.destroy_framebuffer(image.framebuffer, None);
                device.destroy_image_view(image.view, None);
                device.destroy_semaphore(image.rendered, None);
            }
            self.core.swapchains.destroy_swapchain(self.handle, None);
            self.core.surfaces.destroy_surface(self.surface, None);
        }
    }
}

/// What `paint` gets: a command buffer already inside the render pass.
pub struct Frame<'a> {
    pub device: &'a ash::Device,
    pub command: vk::CommandBuffer,
    pub extent: vk::Extent2D,
}

pub struct Vulkan(Arc<Core>);

impl Vulkan {
    pub fn new() -> Result<Self, String> {
        unsafe { Self::create().map_err(|e| format!("Vulkan setup failed: {e}")) }
    }

    unsafe fn create() -> Result<Self, Box<dyn std::error::Error>> {
        let entry = ash::Entry::load()?;
        let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_0);
        let extensions = [khr::surface::NAME.as_ptr(), khr::android_surface::NAME.as_ptr()];
        let info = vk::InstanceCreateInfo::default()
            .application_info(&app)
            .enabled_extension_names(&extensions);
        let instance = entry.create_instance(&info, None)?;

        let physical = *instance.enumerate_physical_devices()?.first().ok_or("no Vulkan device")?;
        // Android guarantees graphics queues can present.
        let family = instance
            .get_physical_device_queue_family_properties(physical)
            .iter()
            .position(|q| q.queue_flags.contains(vk::QueueFlags::GRAPHICS))
            .ok_or("no graphics queue")? as u32;
        let priorities = [1.0];
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&priorities)];
        let extensions = [khr::swapchain::NAME.as_ptr()];
        let info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_extension_names(&extensions);
        let device = instance.create_device(physical, &info, None)?;

        let color = [vk::AttachmentDescription::default()
            .format(FORMAT)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .final_layout(vk::ImageLayout::PRESENT_SRC_KHR)];
        let reference = [vk::AttachmentReference::default().layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
        let subpass = [vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&reference)];
        // Wait for the acquired image before writing to it.
        let dependency = [vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)];
        let info = vk::RenderPassCreateInfo::default()
            .attachments(&color)
            .subpasses(&subpass)
            .dependencies(&dependency);
        let render_pass = device.create_render_pass(&info, None)?;

        let info = vk::CommandPoolCreateInfo::default()
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER)
            .queue_family_index(family);
        let pool = device.create_command_pool(&info, None)?;
        let info = vk::CommandBufferAllocateInfo::default().command_pool(pool).command_buffer_count(1);
        let command = device.allocate_command_buffers(&info)?[0];
        let fence_info = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);

        Ok(Self(Arc::new(Core {
            surfaces: khr::surface::Instance::new(&entry, &instance),
            android: khr::android_surface::Instance::new(&entry, &instance),
            swapchains: khr::swapchain::Device::new(&instance, &device),
            queue: device.get_device_queue(family, 0),
            fence: device.create_fence(&fence_info, None)?,
            acquired: device.create_semaphore(&Default::default(), None)?,
            _entry: entry,
            instance,
            physical,
            device,
            render_pass,
            pool,
            command,
        })))
    }

    /// For building pipelines. It stays valid for the life of this object.
    pub fn device(&self) -> &ash::Device {
        &self.0.device
    }

    /// Pipelines must be created against this pass, with dynamic viewport and
    /// scissor so they survive rotation.
    pub fn render_pass(&self) -> vk::RenderPass {
        self.0.render_pass
    }

    /// Clears to `clear`, records `paint`, and presents. Returns false, after a
    /// short sleep, when no frame could be shown.
    pub fn frame(&mut self, app: &App, clear: [f32; 4], paint: impl FnOnce(&Frame)) -> bool {
        let presented = app.with_window(|window, attachment| {
            unsafe { self.present(window, attachment, clear, paint) }.unwrap_or_else(|e| {
                // Rebuild next frame. Out of date is routine after a resize.
                if e != vk::Result::ERROR_OUT_OF_DATE_KHR {
                    randroid::log(&format!("Vulkan frame failed: {e}"));
                }
                *attachment = None;
                false
            })
        });
        if presented != Some(true) {
            thread::sleep(Duration::from_millis(16));
        }
        presented == Some(true)
    }

    unsafe fn present(
        &self,
        window: &NativeWindow,
        attachment: &mut Attachment,
        clear: [f32; 4],
        paint: impl FnOnce(&Frame),
    ) -> Result<bool, vk::Result> {
        let core = &self.0;
        let device = &core.device;
        let size = (window.width() as u32, window.height() as u32);
        let current = attachment
            .as_ref()
            .and_then(|a| a.downcast_ref::<Swapchain>())
            .is_some_and(|s| Arc::ptr_eq(&s.core, core) && (s.extent.width, s.extent.height) == size);
        if !current {
            *attachment = None;
            *attachment = Some(Box::new(self.swapchain(window)?));
        }
        let Some(chain) = attachment.as_ref().and_then(|a| a.downcast_ref::<Swapchain>()) else {
            return Ok(false);
        };

        device.wait_for_fences(&[core.fence], true, u64::MAX)?;
        // "Suboptimal" is normal on a rotated screen, so it is not an error.
        let (index, _) = core.swapchains.acquire_next_image(chain.handle, u64::MAX, core.acquired, vk::Fence::null())?;
        let image = &chain.images[index as usize];

        device.begin_command_buffer(core.command, &Default::default())?;
        let clear = [vk::ClearValue { color: vk::ClearColorValue { float32: clear } }];
        let pass = vk::RenderPassBeginInfo::default()
            .render_pass(core.render_pass)
            .framebuffer(image.framebuffer)
            .render_area(chain.extent.into())
            .clear_values(&clear);
        device.cmd_begin_render_pass(core.command, &pass, vk::SubpassContents::INLINE);
        let viewport = vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: chain.extent.width as f32,
            height: chain.extent.height as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        device.cmd_set_viewport(core.command, 0, &[viewport]);
        device.cmd_set_scissor(core.command, 0, &[chain.extent.into()]);
        paint(&Frame { device, command: core.command, extent: chain.extent });
        device.cmd_end_render_pass(core.command);
        device.end_command_buffer(core.command)?;

        let wait = [core.acquired];
        let stage = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
        let commands = [core.command];
        let done = [image.rendered];
        let submit = vk::SubmitInfo::default()
            .wait_semaphores(&wait)
            .wait_dst_stage_mask(&stage)
            .command_buffers(&commands)
            .signal_semaphores(&done);
        device.reset_fences(&[core.fence])?;
        device.queue_submit(core.queue, &[submit], core.fence)?;

        let chains = [chain.handle];
        let indices = [index];
        let present = vk::PresentInfoKHR::default()
            .wait_semaphores(&done)
            .swapchains(&chains)
            .image_indices(&indices);
        core.swapchains.queue_present(core.queue, &present)?;
        Ok(true)
    }

    unsafe fn swapchain(&self, window: &NativeWindow) -> Result<Swapchain, vk::Result> {
        let core = &self.0;
        let device = &core.device;
        let info = vk::AndroidSurfaceCreateInfoKHR::default().window(window.as_ptr().cast());
        // Built up in place so that an early return cleans up.
        let mut chain = Swapchain {
            core: core.clone(),
            surface: core.android.create_android_surface(&info, None)?,
            handle: vk::SwapchainKHR::null(),
            extent: vk::Extent2D { width: window.width() as u32, height: window.height() as u32 },
            images: Vec::new(),
        };
        let caps = core.surfaces.get_physical_device_surface_capabilities(core.physical, chain.surface)?;
        let mut count = caps.min_image_count + 1;
        if caps.max_image_count != 0 {
            count = count.min(caps.max_image_count);
        }
        // Let the compositor rotate for us where it can.
        let transform = if caps.supported_transforms.contains(vk::SurfaceTransformFlagsKHR::IDENTITY) {
            vk::SurfaceTransformFlagsKHR::IDENTITY
        } else {
            caps.current_transform
        };
        let alpha = if caps.supported_composite_alpha.contains(vk::CompositeAlphaFlagsKHR::OPAQUE) {
            vk::CompositeAlphaFlagsKHR::OPAQUE
        } else {
            vk::CompositeAlphaFlagsKHR::INHERIT
        };
        let info = vk::SwapchainCreateInfoKHR::default()
            .surface(chain.surface)
            .min_image_count(count)
            .image_format(FORMAT)
            .image_color_space(vk::ColorSpaceKHR::SRGB_NONLINEAR)
            .image_extent(chain.extent)
            .image_array_layers(1)
            .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
            .pre_transform(transform)
            .composite_alpha(alpha)
            .present_mode(vk::PresentModeKHR::FIFO)
            .clipped(true);
        chain.handle = core.swapchains.create_swapchain(&info, None)?;

        for handle in core.swapchains.get_swapchain_images(chain.handle)? {
            let info = vk::ImageViewCreateInfo::default()
                .image(handle)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(FORMAT)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                });
            let view = device.create_image_view(&info, None)?;
            let views = [view];
            let info = vk::FramebufferCreateInfo::default()
                .render_pass(core.render_pass)
                .attachments(&views)
                .width(chain.extent.width)
                .height(chain.extent.height)
                .layers(1);
            chain.images.push(Image {
                view,
                framebuffer: device.create_framebuffer(&info, None)?,
                rendered: device.create_semaphore(&Default::default(), None)?,
            });
        }
        Ok(chain)
    }
}
