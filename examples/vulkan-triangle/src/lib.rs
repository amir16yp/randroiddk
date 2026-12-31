//! A spinning triangle in Vulkan.

use randroid::App;
use randroid_vk::{ash::{self, vk}, Vulkan};

randroid::main!(run);

unsafe fn pipeline(vulkan: &Vulkan) -> Result<(vk::Pipeline, vk::PipelineLayout), vk::Result> {
    let device = vulkan.device();
    let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/triangle.spv"));
    let code = ash::util::read_spv(&mut std::io::Cursor::new(&bytes[..])).expect("bad SPIR-V");
    let module = device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None)?;

    let push = [vk::PushConstantRange::default().stage_flags(vk::ShaderStageFlags::VERTEX).size(8)];
    let layout = device.create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().push_constant_ranges(&push), None)?;

    let stage = |kind, name| vk::PipelineShaderStageCreateInfo::default().stage(kind).module(module).name(name);
    let stages = [stage(vk::ShaderStageFlags::VERTEX, c"vs_main"), stage(vk::ShaderStageFlags::FRAGMENT, c"fs_main")];
    let input = vk::PipelineVertexInputStateCreateInfo::default();
    let assembly = vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
    let raster = vk::PipelineRasterizationStateCreateInfo::default().line_width(1.0);
    let samples = vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let attachment = [vk::PipelineColorBlendAttachmentState::default().color_write_mask(vk::ColorComponentFlags::RGBA)];
    let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&attachment);
    let states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&states);
    let info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&input)
        .input_assembly_state(&assembly)
        .viewport_state(&viewport)
        .rasterization_state(&raster)
        .multisample_state(&samples)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic)
        .layout(layout)
        .render_pass(vulkan.render_pass());
    let pipeline = device
        .create_graphics_pipelines(vk::PipelineCache::null(), &[info], None)
        .map_err(|(_, e)| e)?[0];
    device.destroy_shader_module(module, None);
    Ok((pipeline, layout))
}

fn run(app: &App) {
    let mut vulkan = Vulkan::new().expect("Vulkan unavailable");
    let (pipeline, layout) = unsafe { pipeline(&vulkan) }.expect("pipeline");
    randroid::log("Vulkan ready");
    let mut angle = 0.0f32;
    while app.running() {
        app.events();
        vulkan.frame(app, [0.07, 0.08, 0.13, 1.0], |frame| unsafe {
            let aspect = frame.extent.width as f32 / frame.extent.height as f32;
            let mut push = [0; 8];
            push[..4].copy_from_slice(&angle.to_le_bytes());
            push[4..].copy_from_slice(&aspect.to_le_bytes());
            frame.device.cmd_bind_pipeline(frame.command, vk::PipelineBindPoint::GRAPHICS, pipeline);
            frame.device.cmd_push_constants(frame.command, layout, vk::ShaderStageFlags::VERTEX, 0, &push);
            frame.device.cmd_draw(frame.command, 3, 1, 0, 0);
            angle += 0.02;
        });
    }
    let device = vulkan.device();
    unsafe {
        let _ = device.device_wait_idle();
        device.destroy_pipeline(pipeline, None);
        device.destroy_pipeline_layout(layout, None);
    }
}
