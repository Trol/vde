use std::{io::Cursor, rc::Rc, slice};

use ash::{prelude::VkResult, vk};

use crate::{
    device::Opened,
    error::{Op, Result},
    filming::{Change, turn},
    memory::{Image, WHOLE, described},
};

const PLANES: [(vk::Format, vk::ImageAspectFlags, u32); 2] = [
    (vk::Format::R8_UNORM, vk::ImageAspectFlags::PLANE_0, 1),
    (vk::Format::R8G8_UNORM, vk::ImageAspectFlags::PLANE_1, 2),
];

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub(crate) struct Part {
    pub origin: [f32; 2],
    pub step: [f32; 2],
    pub corner: [i32; 2],
    pub shown: [i32; 2],
    pub size: [i32; 2],
}

pub(crate) struct Parter {
    pub done: vk::Semaphore,
    planes: Vec<Image>,
    coded: vk::Extent2D,
    pub part: Part,
    sampler: vk::Sampler,
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    sets: vk::DescriptorPool,
    set: vk::DescriptorSet,
    pool: vk::CommandPool,
    commands: vk::CommandBuffer,
    opened: Rc<Opened>,
}

impl Part {
    const fn bytes(&self) -> &[u8; size_of::<Self>()] {
        unsafe { &*std::ptr::from_ref(self).cast() }
    }
}

impl Parter {
    pub fn new(opened: &Rc<Opened>, coded: vk::Extent2D, part: Part) -> Result<Self> {
        let planes = PLANES
            .iter()
            .map(|(format, _, smaller)| {
                let extent = vk::Extent2D {
                    width: coded.width / smaller,
                    height: coded.height / smaller,
                };
                let asked = described(extent)
                    .format(*format)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .usage(vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::TRANSFER_SRC);

                Image::created(
                    opened,
                    extent,
                    asked,
                    vk::MemoryAllocateInfo::default(),
                    vk::ComponentSwizzle::IDENTITY,
                )
            })
            .collect::<Result<_>>()?;
        let mut parter = Self {
            done: vk::Semaphore::null(),
            planes,
            coded,
            part,
            sampler: vk::Sampler::null(),
            set_layout: vk::DescriptorSetLayout::null(),
            layout: vk::PipelineLayout::null(),
            pipeline: vk::Pipeline::null(),
            sets: vk::DescriptorPool::null(),
            set: vk::DescriptorSet::null(),
            pool: vk::CommandPool::null(),
            commands: vk::CommandBuffer::null(),
            opened: Rc::clone(opened),
        };

        parter.build().map_err(Op::BeginningAFilm.failed())?;
        Ok(parter)
    }

    fn build(&mut self) -> VkResult<()> {
        const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/film.spv"));

        let raw = &self.opened.raw;
        let sampler = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE);

        self.sampler = unsafe { raw.create_sampler(&sampler, None) }?;

        let binding = |binding, kind| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(binding)
                .descriptor_type(kind)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
        };
        let bindings = [
            binding(0, vk::DescriptorType::COMBINED_IMAGE_SAMPLER),
            binding(1, vk::DescriptorType::STORAGE_IMAGE),
            binding(2, vk::DescriptorType::STORAGE_IMAGE),
        ];
        let set = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);

        self.set_layout = unsafe { raw.create_descriptor_set_layout(&set, None) }?;

        let constants = [vk::PushConstantRange {
            stage_flags: vk::ShaderStageFlags::COMPUTE,
            offset: 0,
            size: size_of::<Part>() as u32,
        }];
        let laid_out = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(slice::from_ref(&self.set_layout))
            .push_constant_ranges(&constants);

        self.layout = unsafe { raw.create_pipeline_layout(&laid_out, None) }?;

        let code = ash::util::read_spv(&mut Cursor::new(SPIRV))
            .map_err(|_| vk::Result::ERROR_INITIALIZATION_FAILED)?;
        let module = unsafe {
            raw.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None)
        }?;
        let asked = vk::ComputePipelineCreateInfo::default()
            .stage(
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::COMPUTE)
                    .module(module)
                    .name(c"parted"),
            )
            .layout(self.layout);
        let built =
            unsafe { raw.create_compute_pipelines(vk::PipelineCache::null(), &[asked], None) };

        unsafe { raw.destroy_shader_module(module, None) };

        self.pipeline = built.map_err(|(_, error)| error)?[0];

        let room = [
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
                descriptor_count: 1,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::STORAGE_IMAGE,
                descriptor_count: 2,
            },
        ];
        let sets = vk::DescriptorPoolCreateInfo::default()
            .max_sets(1)
            .pool_sizes(&room);

        self.sets = unsafe { raw.create_descriptor_pool(&sets, None) }?;

        let asked = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(self.sets)
            .set_layouts(slice::from_ref(&self.set_layout));

        self.set = unsafe { raw.allocate_descriptor_sets(&asked) }?[0];

        let pool = vk::CommandPoolCreateInfo::default()
            .flags(vk::CommandPoolCreateFlags::TRANSIENT)
            .queue_family_index(self.opened.family);

        self.pool = unsafe { raw.create_command_pool(&pool, None) }?;

        let commands = vk::CommandBufferAllocateInfo::default()
            .command_pool(self.pool)
            .command_buffer_count(1);

        self.commands = unsafe { raw.allocate_command_buffers(&commands) }?[0];
        self.done = unsafe { raw.create_semaphore(&vk::SemaphoreCreateInfo::default(), None) }?;
        Ok(())
    }

    pub fn parts(&mut self, picture: &Image, into: vk::Image) -> VkResult<()> {
        self.choose(picture);
        self.write(picture, into)?;

        let commands = [vk::CommandBufferSubmitInfo::default().command_buffer(self.commands)];
        let done = [vk::SemaphoreSubmitInfo::default()
            .semaphore(self.done)
            .stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)];

        let asked = vk::SubmitInfo2::default()
            .command_buffer_infos(&commands)
            .signal_semaphore_infos(&done);

        unsafe {
            self.opened
                .raw
                .queue_submit2(self.opened.queue, &[asked], vk::Fence::null())
        }
    }

    fn choose(&self, picture: &Image) {
        let seen = [vk::DescriptorImageInfo::default()
            .sampler(self.sampler)
            .image_view(picture.view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let written: Vec<_> = self
            .planes
            .iter()
            .map(|plane| {
                [vk::DescriptorImageInfo::default()
                    .image_view(plane.view)
                    .image_layout(vk::ImageLayout::GENERAL)]
            })
            .collect();
        let write = |binding, kind| {
            vk::WriteDescriptorSet::default()
                .dst_set(self.set)
                .dst_binding(binding)
                .descriptor_type(kind)
        };

        let writes = [
            write(0, vk::DescriptorType::COMBINED_IMAGE_SAMPLER).image_info(&seen),
            write(1, vk::DescriptorType::STORAGE_IMAGE).image_info(&written[0]),
            write(2, vk::DescriptorType::STORAGE_IMAGE).image_info(&written[1]),
        ];

        unsafe { self.opened.raw.update_descriptor_sets(&writes, &[]) };
    }

    fn write(&self, picture: &Image, into: vk::Image) -> VkResult<()> {
        const PIXELS_OF_A_GROUP: u32 = 16;

        let raw = &self.opened.raw;
        let family = self.opened.family;
        let handed_over = (
            vk::ImageLayout::GENERAL,
            vk::PipelineStageFlags2::NONE,
            vk::AccessFlags2::NONE,
            vk::QUEUE_FAMILY_FOREIGN_EXT,
        );
        let read = (
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            vk::PipelineStageFlags2::COMPUTE_SHADER,
            vk::AccessFlags2::SHADER_SAMPLED_READ,
            family,
        );
        let nothing = (
            vk::ImageLayout::UNDEFINED,
            vk::PipelineStageFlags2::COMPUTE_SHADER,
            vk::AccessFlags2::NONE,
            family,
        );
        let written = (
            vk::ImageLayout::GENERAL,
            vk::PipelineStageFlags2::COMPUTE_SHADER,
            vk::AccessFlags2::SHADER_STORAGE_WRITE,
            family,
        );
        let sent = (
            vk::ImageLayout::GENERAL,
            vk::PipelineStageFlags2::COPY,
            vk::AccessFlags2::TRANSFER_READ,
            family,
        );
        let unused = (
            vk::ImageLayout::UNDEFINED,
            vk::PipelineStageFlags2::COPY,
            vk::AccessFlags2::NONE,
            vk::QUEUE_FAMILY_IGNORED,
        );
        let filled = (
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            vk::PipelineStageFlags2::COPY,
            vk::AccessFlags2::TRANSFER_WRITE,
            vk::QUEUE_FAMILY_IGNORED,
        );
        let changes = |from, to| {
            self.planes.iter().map(move |plane| Change {
                image: plane.raw,
                range: WHOLE,
                from,
                to,
            })
        };

        let borrows = Change {
            image: picture.raw,
            range: WHOLE,
            from: handed_over,
            to: read,
        };

        unsafe {
            raw.reset_command_pool(self.pool, vk::CommandPoolResetFlags::empty())?;
            raw.begin_command_buffer(
                self.commands,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
        }

        turn(
            raw,
            self.commands,
            changes(nothing, written).chain([borrows]),
        );

        unsafe {
            raw.cmd_bind_pipeline(self.commands, vk::PipelineBindPoint::COMPUTE, self.pipeline);
            raw.cmd_bind_descriptor_sets(
                self.commands,
                vk::PipelineBindPoint::COMPUTE,
                self.layout,
                0,
                &[self.set],
                &[],
            );
            raw.cmd_push_constants(
                self.commands,
                self.layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                self.part.bytes(),
            );
            raw.cmd_dispatch(
                self.commands,
                self.coded.width.div_ceil(PIXELS_OF_A_GROUP),
                self.coded.height.div_ceil(PIXELS_OF_A_GROUP),
                1,
            );
        }

        turn(
            raw,
            self.commands,
            changes(written, sent).chain([
                Change {
                    from: borrows.to,
                    to: borrows.from,
                    ..borrows
                },
                Change {
                    image: into,
                    range: WHOLE,
                    from: unused,
                    to: filled,
                },
            ]),
        );

        for (plane, (_, aspect, _)) in self.planes.iter().zip(PLANES) {
            let layers = |aspect| {
                vk::ImageSubresourceLayers::default()
                    .aspect_mask(aspect)
                    .layer_count(1)
            };
            let whole = vk::ImageCopy::default()
                .src_subresource(layers(vk::ImageAspectFlags::COLOR))
                .dst_subresource(layers(aspect))
                .extent(plane.extent.into());

            unsafe {
                raw.cmd_copy_image(
                    self.commands,
                    plane.raw,
                    vk::ImageLayout::GENERAL,
                    into,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &[whole],
                );
            }
        }

        unsafe { raw.end_command_buffer(self.commands) }
    }
}

impl Drop for Parter {
    fn drop(&mut self) {
        let raw = &self.opened.raw;

        unsafe {
            let _ = raw.device_wait_idle();

            raw.destroy_semaphore(self.done, None);
            raw.destroy_command_pool(self.pool, None);
            raw.destroy_descriptor_pool(self.sets, None);
            raw.destroy_pipeline(self.pipeline, None);
            raw.destroy_pipeline_layout(self.layout, None);
            raw.destroy_descriptor_set_layout(self.set_layout, None);
            raw.destroy_sampler(self.sampler, None);
        }
    }
}

#[cfg(test)]
mod tests;
