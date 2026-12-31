use std::{
    cell::{Cell, RefCell},
    fmt, io,
    ops::Range,
    rc::Rc,
    slice,
    sync::atomic::{AtomicU64, Ordering},
};

use ash::{prelude::VkResult, vk};
use vde_core::{DmaBuf, Size};

use crate::{
    device::{Depth, Opened, extent_of},
    error::{Error, Op, Result},
    memory::{Drawn, For, Image, Mapped},
    painter::Change,
    pipelines::Pipelines,
};

#[derive(Default)]
struct Sending {
    is_under_way: bool,
    was_ever: bool,
    sent: Option<Mapped>,
}

struct Sender {
    pool: vk::CommandPool,
    commands: vk::CommandBuffer,
    finished: vk::Fence,
    bytes_of_a_pixel: u32,
    sending: RefCell<Sending>,
    opened: Rc<Opened>,
}

impl Sender {
    fn new(opened: &Rc<Opened>, bytes_of_a_pixel: u32) -> VkResult<Self> {
        let mut sender = Self {
            pool: vk::CommandPool::null(),
            commands: vk::CommandBuffer::null(),
            finished: vk::Fence::null(),
            bytes_of_a_pixel,
            sending: RefCell::default(),
            opened: Rc::clone(opened),
        };
        let raw = &opened.raw;
        let pool = vk::CommandPoolCreateInfo::default()
            .flags(vk::CommandPoolCreateFlags::TRANSIENT)
            .queue_family_index(opened.family);

        sender.pool = unsafe { raw.create_command_pool(&pool, None) }?;

        let commands = vk::CommandBufferAllocateInfo::default()
            .command_pool(sender.pool)
            .command_buffer_count(1);

        sender.commands = unsafe { raw.allocate_command_buffers(&commands) }?[0];
        sender.finished = unsafe { raw.create_fence(&vk::FenceCreateInfo::default(), None) }?;
        Ok(sender)
    }

    fn fill(
        &self,
        image: &Image,
        stride: u32,
        rows: Range<u32>,
        read: impl FnOnce(Range<u32>, &mut [u8]) -> io::Result<()>,
    ) -> Result<()> {
        let extent = image.extent;
        let whole = 0..extent.height;
        let bytes_of_a_pixel = self.bytes_of_a_pixel;

        if !stride.is_multiple_of(bytes_of_a_pixel) || stride / bytes_of_a_pixel < extent.width {
            return Err(Error::Stride { stride });
        }

        let mut sending = self.sending.borrow_mut();

        self.wait(&mut sending)?;

        let length = stride as usize * extent.height as usize;
        let (mut sent, rows) = match sending.sent.take() {
            Some(sent) if sent.length == length => {
                (sent, rows.start.min(whole.end)..rows.end.min(whole.end))
            }

            _ => (Mapped::of(&self.opened, length, For::Sending)?, whole),
        };

        if !rows.is_empty() {
            let bytes = rows.start as usize * stride as usize..rows.end as usize * stride as usize;

            read(rows.clone(), &mut sent.bytes_mut()[bytes])
                .map_err(|source| Error::Unreadable { source })?;
            self.send(
                &mut sending,
                image,
                sent.raw,
                stride / bytes_of_a_pixel,
                rows,
            )
            .map_err(Op::SendingAPicture.failed())?;
        }

        sending.sent = Some(sent);

        Ok(())
    }

    fn wait(&self, sending: &mut Sending) -> Result<()> {
        if sending.is_under_way {
            unsafe {
                self.opened
                    .raw
                    .wait_for_fences(&[self.finished], true, u64::MAX)
            }
            .map_err(Op::WaitingForTheGpu.failed())?;

            sending.is_under_way = false;
        }

        Ok(())
    }

    fn send(
        &self,
        sending: &mut Sending,
        image: &Image,
        from: vk::Buffer,
        pixels_of_a_row: u32,
        rows: Range<u32>,
    ) -> VkResult<()> {
        let opened = &self.opened;
        let raw = &opened.raw;
        let extent = image.extent;
        let image = image.raw;
        let read = (
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            vk::PipelineStageFlags2::FRAGMENT_SHADER,
            vk::AccessFlags2::SHADER_SAMPLED_READ,
            opened.family,
        );
        let written = (
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            vk::PipelineStageFlags2::COPY,
            vk::AccessFlags2::TRANSFER_WRITE,
            opened.family,
        );
        let before = if sending.was_ever {
            (read.0, read.1, vk::AccessFlags2::NONE, read.3)
        } else {
            (
                vk::ImageLayout::UNDEFINED,
                vk::PipelineStageFlags2::NONE,
                vk::AccessFlags2::NONE,
                read.3,
            )
        };
        let once = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        let part = vk::BufferImageCopy::default()
            .buffer_offset(
                u64::from(rows.start)
                    * u64::from(pixels_of_a_row)
                    * u64::from(self.bytes_of_a_pixel),
            )
            .buffer_row_length(pixels_of_a_row)
            .image_offset(vk::Offset3D {
                y: rows.start as i32,
                ..vk::Offset3D::default()
            })
            .image_extent(vk::Extent3D {
                width: extent.width,
                height: rows.end - rows.start,
                depth: 1,
            })
            .image_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            });
        let commands = [vk::CommandBufferSubmitInfo::default().command_buffer(self.commands)];
        let asked = [vk::SubmitInfo2::default().command_buffer_infos(&commands)];

        unsafe {
            raw.reset_command_pool(self.pool, vk::CommandPoolResetFlags::empty())?;
            raw.begin_command_buffer(self.commands, &once)?;
        }

        Change::record(
            &[Change {
                image,
                from: before,
                to: written,
            }],
            raw,
            self.commands,
        );

        unsafe {
            raw.cmd_copy_buffer_to_image(self.commands, from, image, written.0, &[part]);
        }

        Change::record(
            &[Change {
                image,
                from: written,
                to: read,
            }],
            raw,
            self.commands,
        );

        unsafe {
            raw.end_command_buffer(self.commands)?;
            raw.reset_fences(slice::from_ref(&self.finished))?;
            raw.queue_submit2(opened.queue, &asked, self.finished)?;
        }

        sending.is_under_way = true;
        sending.was_ever = true;
        Ok(())
    }
}

impl Drop for Sender {
    fn drop(&mut self) {
        let _ = self.wait(&mut self.sending.borrow_mut());
        let raw = &self.opened.raw;

        unsafe {
            raw.destroy_fence(self.finished, None);
            raw.destroy_command_pool(self.pool, None);
        }
    }
}

pub struct Texture {
    pub(crate) number: u64,
    filled: Cell<u64>,
    pub(crate) set: vk::DescriptorSet,
    sets: vk::DescriptorPool,
    sender: Option<Sender>,
    image: Image,
    bits: Option<u32>,
    pipelines: Rc<Pipelines>,
}

impl fmt::Debug for Texture {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Texture")
            .field("width", &self.image.extent.width)
            .field("height", &self.image.extent.height)
            .finish_non_exhaustive()
    }
}

impl Texture {
    pub fn new(pipelines: &Rc<Pipelines>, size: Size, has_alpha: bool) -> Result<Self> {
        Self::in_depth(pipelines, size, Depth::Eight, has_alpha)
    }

    pub fn in_depth(
        pipelines: &Rc<Pipelines>,
        size: Size,
        depth: Depth,
        has_alpha: bool,
    ) -> Result<Self> {
        let image = Image::of_a_picture(&pipelines.opened, extent_of(size)?, depth, has_alpha)?;
        let width = image.extent.width;
        let bytes_of_a_pixel = depth.bytes_of_a_pixel() as u32;
        let sender = Sender::new(&pipelines.opened, bytes_of_a_pixel)
            .map_err(Op::CreatingAnImage.failed())?;
        let bits = match depth {
            Depth::Eight => Some(8),
            Depth::Ten => Some(10),
            Depth::Half => None,
        };

        let texture = Self::of(pipelines, image, bits, Some(sender))?;

        texture.fill(width * bytes_of_a_pixel, |_| Ok(()))?;
        Ok(texture)
    }

    pub fn over(pipelines: &Rc<Pipelines>, drawn: &DmaBuf) -> Result<Self> {
        let image = Image::of_a_program(&pipelines.opened, drawn)?;

        Self::of(pipelines, image, Drawn::bits_of_a_code(drawn.format), None)
    }

    pub(crate) fn of_light(pipelines: &Rc<Pipelines>, extent: vk::Extent2D) -> Result<Self> {
        let image = Image::of_light(&pipelines.opened, extent)?;

        Self::of(pipelines, image, None, None)
    }

    pub(crate) const fn image(&self) -> &Image {
        &self.image
    }

    pub(crate) const fn extent(&self) -> vk::Extent2D {
        self.image.extent
    }

    pub const fn bits_of_a_code(&self) -> Option<u32> {
        self.bits
    }

    pub fn fill(&self, stride: u32, read: impl FnOnce(&mut [u8]) -> io::Result<()>) -> Result<()> {
        self.fill_rows(stride, 0..self.image.extent.height, |_, bytes| read(bytes))
    }

    pub fn fill_rows(
        &self,
        stride: u32,
        rows: Range<u32>,
        read: impl FnOnce(Range<u32>, &mut [u8]) -> io::Result<()>,
    ) -> Result<()> {
        self.filled.set(self.filled.get() + 1);
        self.sender
            .as_ref()
            .ok_or(Error::NotOurs)?
            .fill(&self.image, stride, rows, read)
    }

    pub(crate) const fn height(&self) -> u32 {
        self.image.extent.height
    }

    pub(crate) const fn version(&self) -> u64 {
        self.filled.get()
    }

    pub(crate) fn of_a_program(&self) -> Option<vk::Image> {
        self.sender.is_none().then_some(self.image.raw)
    }

    pub(crate) fn is_kept_by(&self, opened: &Rc<Opened>) -> bool {
        Rc::ptr_eq(&self.pipelines.opened, opened)
    }

    fn of(
        pipelines: &Rc<Pipelines>,
        image: Image,
        bits: Option<u32>,
        sender: Option<Sender>,
    ) -> Result<Self> {
        static LAST_NUMBER: AtomicU64 = AtomicU64::new(1 << 63);

        let mut texture = Self {
            number: LAST_NUMBER.fetch_add(1, Ordering::Relaxed),
            filled: Cell::default(),
            set: vk::DescriptorSet::null(),
            sets: vk::DescriptorPool::null(),
            sender,
            image,
            bits,
            pipelines: Rc::clone(pipelines),
        };

        texture.prepare().map_err(Op::CreatingAnImage.failed())?;
        Ok(texture)
    }

    fn prepare(&mut self) -> VkResult<()> {
        let raw = &self.pipelines.opened.raw;
        let kinds = [vk::DescriptorPoolSize {
            ty: vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
            descriptor_count: 1,
        }];
        let sets = vk::DescriptorPoolCreateInfo::default()
            .max_sets(1)
            .pool_sizes(&kinds);

        self.sets = unsafe { raw.create_descriptor_pool(&sets, None) }?;

        let layouts = [self.pipelines.picture_layout];
        let set = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(self.sets)
            .set_layouts(&layouts);

        self.set = unsafe { raw.allocate_descriptor_sets(&set) }?[0];

        let seen = [vk::DescriptorImageInfo {
            sampler: self.pipelines.sampler,
            image_view: self.image.view,
            image_layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        }];
        let write = vk::WriteDescriptorSet::default()
            .dst_set(self.set)
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .image_info(&seen);

        unsafe { raw.update_descriptor_sets(&[write], &[]) };
        Ok(())
    }
}

impl Drop for Texture {
    fn drop(&mut self) {
        unsafe {
            self.pipelines
                .opened
                .raw
                .destroy_descriptor_pool(self.sets, None);
        }
    }
}
