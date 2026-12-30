use std::{
    os::fd::{FromRawFd, OwnedFd},
    rc::Rc,
    slice,
};

use ash::{prelude::VkResult, vk};
use vde_core::{DmaBuf, Size};

use crate::{
    device::{Opened, extent_of},
    error::{Op, Result},
    memory::{For, Image, Mapped, WHOLE},
    pipelines::{Correction, Look, Pipelines, Quad, SEEN_BY_BOTH},
};

const FIRST_QUADS: usize = 256;
const BYTES_OF_A_PIXEL: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Half {
    #[default]
    First,
    Second,
}

impl Half {
    pub const fn other(self) -> Self {
        match self {
            Self::First => Self::Second,
            Self::Second => Self::First,
        }
    }
}

struct Turn {
    image: vk::Image,
    from: (
        vk::ImageLayout,
        vk::PipelineStageFlags2,
        vk::AccessFlags2,
        u32,
    ),
    to: (
        vk::ImageLayout,
        vk::PipelineStageFlags2,
        vk::AccessFlags2,
        u32,
    ),
}

pub struct Painter {
    pool: vk::CommandPool,
    commands: vk::CommandBuffer,
    sets: vk::DescriptorPool,
    set: vk::DescriptorSet,
    finished: vk::Fence,
    done: vk::Semaphore,
    quads: Mapped,
    light: Image,
    halves: [Image; 2],
    painted: Option<Half>,
    is_drawing: bool,
    size: Size,
    pipelines: Rc<Pipelines>,
}

impl Painter {
    pub fn new(pipelines: &Rc<Pipelines>, size: Size, modifiers: &[u64]) -> Result<Self> {
        let opened = &pipelines.opened;
        let extent = extent_of(size)?;
        let half = || Image::to_show(opened, extent, modifiers);

        let mut painter = Self {
            pool: vk::CommandPool::null(),
            commands: vk::CommandBuffer::null(),
            sets: vk::DescriptorPool::null(),
            set: vk::DescriptorSet::null(),
            finished: vk::Fence::null(),
            done: vk::Semaphore::null(),
            quads: Mapped::of(opened, FIRST_QUADS * size_of::<Quad>(), For::Quads)?,
            light: Image::of_light(opened, extent)?,
            halves: [half()?, half()?],
            painted: None,
            is_drawing: false,
            size,
            pipelines: Rc::clone(pipelines),
        };

        painter.prepare().map_err(Op::CreatingAPainter.failed())?;
        painter.read_from_the_set();

        Ok(painter)
    }

    pub fn exported(&self, half: Half) -> Result<DmaBuf> {
        self.half(half).exported(self.size)
    }

    pub fn paint(
        &mut self,
        quads: &[Quad],
        correction: &Correction,
        onto: Half,
    ) -> Result<Option<OwnedFd>> {
        self.wait()?;
        self.hold(quads)?;

        let done = self
            .draw(quads.len(), correction, onto)
            .map_err(Op::Drawing.failed())?;

        self.painted = Some(onto);
        Ok(done)
    }

    pub fn pixels(&mut self) -> Result<Option<Vec<u8>>> {
        let Some(painted) = self.painted else {
            return Ok(None);
        };

        self.wait()?;

        let extent = self.light.extent;
        let length = extent.width as usize * extent.height as usize * BYTES_OF_A_PIXEL;
        let read = Mapped::of(self.opened(), length, For::ReadingBack)?;

        self.copy(painted, &read)
            .map_err(Op::ReadingBack.failed())?;
        self.wait()?;

        Ok(Some(read.bytes().to_vec()))
    }

    const fn half(&self, half: Half) -> &Image {
        let [first, second] = &self.halves;

        match half {
            Half::First => first,
            Half::Second => second,
        }
    }

    fn opened(&self) -> &Rc<Opened> {
        &self.pipelines.opened
    }

    fn prepare(&mut self) -> VkResult<()> {
        let pipelines = Rc::clone(&self.pipelines);
        let raw = &pipelines.opened.raw;

        let pool = vk::CommandPoolCreateInfo::default()
            .flags(vk::CommandPoolCreateFlags::TRANSIENT)
            .queue_family_index(pipelines.opened.family);

        self.pool = unsafe { raw.create_command_pool(&pool, None) }?;

        let commands = vk::CommandBufferAllocateInfo::default()
            .command_pool(self.pool)
            .command_buffer_count(1);

        self.commands = unsafe { raw.allocate_command_buffers(&commands) }?[0];

        let kinds = [
            vk::DescriptorType::STORAGE_BUFFER,
            vk::DescriptorType::SAMPLED_IMAGE,
        ]
        .map(|ty| vk::DescriptorPoolSize {
            ty,
            descriptor_count: 1,
        });
        let sets = vk::DescriptorPoolCreateInfo::default()
            .max_sets(1)
            .pool_sizes(&kinds);

        self.sets = unsafe { raw.create_descriptor_pool(&sets, None) }?;

        let layouts = [pipelines.set_layout];
        let set = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(self.sets)
            .set_layouts(&layouts);

        self.set = unsafe { raw.allocate_descriptor_sets(&set) }?[0];

        self.finished = unsafe { raw.create_fence(&vk::FenceCreateInfo::default(), None) }?;
        Ok(())
    }

    fn read_from_the_set(&self) {
        let quads = [vk::DescriptorBufferInfo {
            buffer: self.quads.raw,
            offset: 0,
            range: vk::WHOLE_SIZE,
        }];
        let light = [vk::DescriptorImageInfo {
            sampler: vk::Sampler::null(),
            image_view: self.light.view,
            image_layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        }];
        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_set(self.set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&quads),
            vk::WriteDescriptorSet::default()
                .dst_set(self.set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&light),
        ];

        unsafe { self.opened().raw.update_descriptor_sets(&writes, &[]) };
    }

    fn wait(&mut self) -> Result<()> {
        if self.is_drawing {
            unsafe {
                self.opened()
                    .raw
                    .wait_for_fences(&[self.finished], true, u64::MAX)
            }
            .map_err(Op::WaitingForTheGpu.failed())?;

            self.is_drawing = false;
        }

        Ok(())
    }

    fn hold(&mut self, quads: &[Quad]) -> Result<()> {
        if size_of_val(quads) > self.quads.length {
            let length = quads.len().next_power_of_two() * size_of::<Quad>();

            self.quads = Mapped::of(self.opened(), length, For::Quads)?;
            self.read_from_the_set();
        }

        self.quads.write(quads);
        Ok(())
    }

    fn draw(
        &mut self,
        count: usize,
        correction: &Correction,
        onto: Half,
    ) -> VkResult<Option<OwnedFd>> {
        let count = u32::try_from(count).map_err(|_| vk::Result::ERROR_OUT_OF_HOST_MEMORY)?;
        let family = self.opened().family;
        let nothing = (
            vk::ImageLayout::UNDEFINED,
            vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
            vk::AccessFlags2::NONE,
            family,
        );
        let drawn = (
            vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
            vk::AccessFlags2::COLOR_ATTACHMENT_WRITE | vk::AccessFlags2::COLOR_ATTACHMENT_READ,
            family,
        );
        let read = (
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            vk::PipelineStageFlags2::FRAGMENT_SHADER,
            vk::AccessFlags2::SHADER_SAMPLED_READ,
            family,
        );
        let handed_over = (
            vk::ImageLayout::GENERAL,
            vk::PipelineStageFlags2::NONE,
            vk::AccessFlags2::NONE,
            vk::QUEUE_FAMILY_FOREIGN_EXT,
        );
        let (light, shown) = (self.light.raw, self.half(onto).raw);

        self.begin()?;
        self.constants(correction);

        self.turn(&[Turn {
            image: light,
            from: nothing,
            to: drawn,
        }]);
        self.pass(
            self.light.view,
            vk::AttachmentLoadOp::CLEAR,
            self.pipelines.quads,
            [6, count],
        );
        self.turn(&[
            Turn {
                image: light,
                from: drawn,
                to: read,
            },
            Turn {
                image: shown,
                from: nothing,
                to: drawn,
            },
        ]);
        self.pass(
            self.half(onto).view,
            vk::AttachmentLoadOp::DONT_CARE,
            self.pipelines.screen,
            [3, 1],
        );
        self.turn(&[Turn {
            image: shown,
            from: drawn,
            to: handed_over,
        }]);

        self.submit_and_export()
    }

    fn begin(&self) -> VkResult<()> {
        let raw = &self.opened().raw;
        let once = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);

        unsafe {
            raw.reset_command_pool(self.pool, vk::CommandPoolResetFlags::empty())?;
            raw.begin_command_buffer(self.commands, &once)
        }
    }

    fn constants(&self, correction: &Correction) {
        let raw = &self.opened().raw;
        let extent = self.light.extent;
        let viewport = vk::Viewport {
            width: extent.width as f32,
            height: extent.height as f32,
            max_depth: 1.0,
            ..vk::Viewport::default()
        };

        unsafe {
            raw.cmd_set_viewport(self.commands, 0, &[viewport]);
            raw.cmd_set_scissor(self.commands, 0, &[extent.into()]);
            raw.cmd_bind_descriptor_sets(
                self.commands,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipelines.layout,
                0,
                &[self.set],
                &[],
            );
            raw.cmd_push_constants(
                self.commands,
                self.pipelines.layout,
                SEEN_BY_BOTH,
                0,
                Look::new(extent, correction).bytes(),
            );
        }
    }

    fn turn(&self, turns: &[Turn]) {
        let barriers: Vec<_> = turns
            .iter()
            .map(|Turn { image, from, to }| {
                vk::ImageMemoryBarrier2::default()
                    .image(*image)
                    .subresource_range(WHOLE)
                    .old_layout(from.0)
                    .src_stage_mask(from.1)
                    .src_access_mask(from.2)
                    .src_queue_family_index(from.3)
                    .new_layout(to.0)
                    .dst_stage_mask(to.1)
                    .dst_access_mask(to.2)
                    .dst_queue_family_index(to.3)
            })
            .collect();
        let asked = vk::DependencyInfo::default().image_memory_barriers(&barriers);

        unsafe {
            self.opened()
                .raw
                .cmd_pipeline_barrier2(self.commands, &asked);
        }
    }

    fn pass(
        &self,
        onto: vk::ImageView,
        begins: vk::AttachmentLoadOp,
        pipeline: vk::Pipeline,
        [vertices, instances]: [u32; 2],
    ) {
        const BLACK: vk::ClearValue = vk::ClearValue {
            color: vk::ClearColorValue {
                float32: [0.0, 0.0, 0.0, 1.0],
            },
        };

        let raw = &self.opened().raw;
        let attached = [vk::RenderingAttachmentInfo::default()
            .image_view(onto)
            .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .load_op(begins)
            .store_op(vk::AttachmentStoreOp::STORE)
            .clear_value(BLACK)];
        let asked = vk::RenderingInfo::default()
            .render_area(self.light.extent.into())
            .layer_count(1)
            .color_attachments(&attached);

        unsafe {
            raw.cmd_begin_rendering(self.commands, &asked);

            if instances > 0 {
                raw.cmd_bind_pipeline(self.commands, vk::PipelineBindPoint::GRAPHICS, pipeline);
                raw.cmd_draw(self.commands, vertices, instances, 0, 0);
            }

            raw.cmd_end_rendering(self.commands);
        }
    }

    fn submit_and_export(&mut self) -> VkResult<Option<OwnedFd>> {
        let pipelines = Rc::clone(&self.pipelines);
        let raw = &pipelines.opened.raw;

        let mut exported = vk::ExportSemaphoreCreateInfo::default()
            .handle_types(vk::ExternalSemaphoreHandleTypeFlags::SYNC_FD);
        let asked = vk::SemaphoreCreateInfo::default().push_next(&mut exported);
        let done = unsafe { raw.create_semaphore(&asked, None) }?;

        unsafe { raw.destroy_semaphore(std::mem::replace(&mut self.done, done), None) };

        let signalled = [vk::SemaphoreSubmitInfo::default()
            .semaphore(done)
            .stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)];

        self.submit(&signalled)?;

        let asked = vk::SemaphoreGetFdInfoKHR::default()
            .semaphore(done)
            .handle_type(vk::ExternalSemaphoreHandleTypeFlags::SYNC_FD);
        let fd = unsafe { pipelines.opened.semaphore_fd.get_semaphore_fd(&asked) }?;

        Ok((fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd) }))
    }

    fn submit(&mut self, signalled: &[vk::SemaphoreSubmitInfo<'_>]) -> VkResult<()> {
        let raw = &self.opened().raw;
        let commands = [vk::CommandBufferSubmitInfo::default().command_buffer(self.commands)];
        let asked = [vk::SubmitInfo2::default()
            .command_buffer_infos(&commands)
            .signal_semaphore_infos(signalled)];

        unsafe {
            raw.end_command_buffer(self.commands)?;
            raw.reset_fences(slice::from_ref(&self.finished))?;
            raw.queue_submit2(self.opened().queue, &asked, self.finished)?;
        }

        self.is_drawing = true;
        Ok(())
    }

    fn copy(&mut self, half: Half, into: &Mapped) -> VkResult<()> {
        let opened = self.opened();
        let image = self.half(half).raw;
        let shown = (
            vk::ImageLayout::GENERAL,
            vk::PipelineStageFlags2::NONE,
            vk::AccessFlags2::NONE,
            vk::QUEUE_FAMILY_FOREIGN_EXT,
        );
        let read = (
            vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
            vk::PipelineStageFlags2::COPY,
            vk::AccessFlags2::TRANSFER_READ,
            opened.family,
        );
        let whole = vk::BufferImageCopy::default()
            .image_extent(self.light.extent.into())
            .image_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            });

        self.begin()?;
        self.turn(&[Turn {
            image,
            from: shown,
            to: read,
        }]);

        unsafe {
            opened
                .raw
                .cmd_copy_image_to_buffer(self.commands, image, read.0, into.raw, &[whole]);
        }

        self.turn(&[Turn {
            image,
            from: read,
            to: shown,
        }]);
        self.submit(&[])
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        let raw = &self.pipelines.opened.raw;

        unsafe {
            let _ = raw.device_wait_idle();

            raw.destroy_semaphore(self.done, None);
            raw.destroy_fence(self.finished, None);
            raw.destroy_descriptor_pool(self.sets, None);
            raw.destroy_command_pool(self.pool, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use vde_core::{DmaBuf, Size};

    use super::{Half, Painter};
    use crate::{Adapter, Correction, Curve, Device, Error, Instance, Pipelines, Quad};

    const SIZE: Size = Size {
        width: 64,
        height: 32,
    };
    const AS_IT_IS: Correction = Correction {
        rows: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        curve: Curve::Gamma(1.0),
    };

    fn device() -> Device {
        let instance = Instance::open().unwrap();
        let adapters = instance.adapters().unwrap();
        let able = adapters
            .iter()
            .find(|adapter| adapter.can_draw_the_desktop())
            .unwrap();

        instance.device(able).unwrap()
    }

    fn painter(device: &Device) -> Painter {
        let modifiers = device.modifiers(SIZE).unwrap();

        Painter::new(&Pipelines::new(device).unwrap(), SIZE, &modifiers).unwrap()
    }

    fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 3] {
        let at = (y * SIZE.width as usize + x) * 4;

        [pixels[at + 2], pixels[at + 1], pixels[at]]
    }

    fn quad(area: [f32; 4], colour: [f32; 4], corner: f32) -> Quad {
        Quad {
            area,
            colour,
            corner,
        }
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn quads_are_laid_over_each_other_in_light_with_their_corners_cut() {
        let mut painter = painter(&device());

        assert_eq!(painter.pixels().unwrap(), None);

        painter
            .paint(
                &[
                    quad([0.0, 0.0, 32.0, 32.0], [1.0, 0.0, 0.0, 1.0], 0.0),
                    quad([0.0, 0.0, 32.0, 32.0], [0.0, 0.0, 1.0, 0.5], 8.0),
                ],
                &AS_IT_IS,
                Half::Second,
            )
            .unwrap();

        let pixels = painter.pixels().unwrap().unwrap();

        assert_eq!(pixel(&pixels, 0, 0), [255, 0, 0]);
        assert_eq!(pixel(&pixels, 63, 31), [0, 0, 0]);

        let [red, green, blue] = pixel(&pixels, 16, 16);

        assert!(red.abs_diff(128) <= 1 && green == 0 && blue.abs_diff(128) <= 1);
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn more_quads_than_there_was_room_for_are_all_drawn() {
        let mut painter = painter(&device());
        let columns: Vec<Quad> = (0..SIZE.width * SIZE.height)
            .map(|at| {
                let (x, y) = (at % SIZE.width, at / SIZE.width);

                quad([x as f32, y as f32, 1.0, 1.0], [1.0; 4], 0.0)
            })
            .collect();

        painter
            .paint(&columns[..1], &AS_IT_IS, Half::First)
            .unwrap();
        painter.paint(&columns, &AS_IT_IS, Half::Second).unwrap();

        let pixels = painter.pixels().unwrap().unwrap();

        assert!(pixels.iter().all(|value| *value == u8::MAX));
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn an_image_is_exported_in_a_layout_that_was_asked_for() {
        let device = device();
        let modifiers = device.modifiers(SIZE).unwrap();
        let painter = painter(&device);

        let exported = painter.exported(Half::First).unwrap();

        assert!(modifiers.contains(&exported.modifier));
        assert_eq!(exported.format, DmaBuf::XRGB8888);
        assert_eq!(exported.size, SIZE);
        assert!(exported.planes[0].stride >= 64 * 4);
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn a_painter_without_a_layout_or_a_size_is_refused() {
        let device = device();
        let pipelines = Pipelines::new(&device).unwrap();
        let flat = Size { height: 0, ..SIZE };

        assert!(matches!(
            Painter::new(&pipelines, SIZE, &[]),
            Err(Error::NoCommonLayout)
        ));
        assert!(matches!(
            Painter::new(&pipelines, flat, &[DmaBuf::LINEAR]),
            Err(Error::NoSuchSize { height: 0, .. })
        ));
        assert!(matches!(
            device.modifiers(flat),
            Err(Error::NoSuchSize { .. })
        ));
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn an_adapter_that_is_gone_is_an_error_naming_it() {
        let instance = Instance::open().unwrap();
        let gone = Adapter {
            uuid: [0xff; 16],
            ..instance.adapters().unwrap().swap_remove(0)
        };

        assert!(matches!(
            instance.device(&gone),
            Err(Error::DeviceGone { name }) if name == gone.name
        ));
    }
}
