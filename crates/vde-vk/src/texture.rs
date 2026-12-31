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

#[cfg(any(test, feature = "stand-ins"))]
use crate::memory::extent_of_the_colour;
use crate::{
    device::{Depth, Opened, extent_of},
    error::{Error, Op, Result},
    memory::{Drawn, For, Image, InTwoPlanes, Mapped},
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

struct Plane {
    sender: Option<Sender>,
    image: Image,
}

impl Plane {
    const fn drawn_elsewhere(image: Image) -> Self {
        Self {
            sender: None,
            image,
        }
    }

    fn fill(
        &self,
        stride: u32,
        rows: Range<u32>,
        read: impl FnOnce(Range<u32>, &mut [u8]) -> io::Result<()>,
    ) -> Result<()> {
        self.sender
            .as_ref()
            .ok_or(Error::NotOurs)?
            .fill(&self.image, stride, rows, read)
    }
}

pub struct Texture {
    pub(crate) number: u64,
    filled: Cell<u64>,
    pub(crate) set: vk::DescriptorSet,
    sets: vk::DescriptorPool,
    first: Plane,
    of_colour: Option<Plane>,
    bits: Option<u32>,
    pipelines: Rc<Pipelines>,
}

impl fmt::Debug for Texture {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Texture")
            .field("width", &self.extent().width)
            .field("height", &self.extent().height)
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

        let texture = Self::of(
            pipelines,
            Plane {
                sender: Some(sender),
                image,
            },
            None,
            bits,
        )?;

        texture.fill(width * bytes_of_a_pixel, |_| Ok(()))?;
        Ok(texture)
    }

    pub fn over(pipelines: &Rc<Pipelines>, drawn: &DmaBuf) -> Result<Self> {
        let opened = &pipelines.opened;
        let bits = Drawn::bits_of_a_code(drawn.format);

        if let Some(written) = InTwoPlanes::of_code(drawn.format) {
            let [first, of_colour] =
                Image::planes_of_a_program(opened, drawn, written)?.map(Plane::drawn_elsewhere);

            return Self::of(pipelines, first, Some(of_colour), bits);
        }

        let image = Image::of_a_program(opened, drawn)?;

        Self::of(pipelines, Plane::drawn_elsewhere(image), None, bits)
    }

    #[cfg(any(test, feature = "stand-ins"))]
    pub fn in_yuv(
        pipelines: &Rc<Pipelines>,
        size: Size,
        format: u32,
        planes: [&[u8]; 2],
    ) -> Result<Self> {
        let written = InTwoPlanes::of_code(format).ok_or(Error::Format { format })?;
        let extent = extent_of(size)?;
        let bytes_of_a_sample = written.bits.div_ceil(8);

        let plane = |extent: vk::Extent2D, format, samples: u32, bytes: &[u8]| {
            let opened = &pipelines.opened;
            let bytes_of_a_pixel = samples * bytes_of_a_sample;

            let sender =
                Sender::new(opened, bytes_of_a_pixel).map_err(Op::CreatingAnImage.failed())?;
            let plane = Plane {
                sender: Some(sender),
                image: Image::of_a_plane(opened, extent, format)?,
            };

            plane.fill(
                extent.width * bytes_of_a_pixel,
                0..extent.height,
                |_, into| {
                    into.copy_from_slice(bytes);
                    Ok(())
                },
            )?;
            Ok(plane)
        };
        let [of_light, of_colour] = written.planes;

        Self::of(
            pipelines,
            plane(extent, of_light, 1, planes[0])?,
            Some(plane(
                extent_of_the_colour(extent)?,
                of_colour,
                2,
                planes[1],
            )?),
            Some(written.bits),
        )
    }

    pub(crate) fn of_light(pipelines: &Rc<Pipelines>, extent: vk::Extent2D) -> Result<Self> {
        let image = Image::of_light(&pipelines.opened, extent)?;

        Self::of(pipelines, Plane::drawn_elsewhere(image), None, None)
    }

    pub(crate) const fn image(&self) -> &Image {
        &self.first.image
    }

    pub(crate) const fn extent(&self) -> vk::Extent2D {
        self.first.image.extent
    }

    pub const fn bits_of_a_code(&self) -> Option<u32> {
        self.bits
    }

    pub fn fill(&self, stride: u32, read: impl FnOnce(&mut [u8]) -> io::Result<()>) -> Result<()> {
        self.fill_rows(stride, 0..self.height(), |_, bytes| read(bytes))
    }

    pub fn fill_rows(
        &self,
        stride: u32,
        rows: Range<u32>,
        read: impl FnOnce(Range<u32>, &mut [u8]) -> io::Result<()>,
    ) -> Result<()> {
        self.filled.set(self.filled.get() + 1);
        self.first.fill(stride, rows, read)
    }

    pub const fn height(&self) -> u32 {
        self.extent().height
    }

    pub const fn is_in_yuv(&self) -> bool {
        self.of_colour.is_some()
    }

    pub(crate) const fn version(&self) -> u64 {
        self.filled.get()
    }

    pub(crate) fn of_a_program(&self) -> impl Iterator<Item = vk::Image> {
        self.planes()
            .filter_map(|(image, is_of_a_program)| is_of_a_program.then_some(image))
    }

    pub(crate) fn planes(&self) -> impl Iterator<Item = (vk::Image, bool)> {
        [Some(&self.first), self.of_colour.as_ref()]
            .into_iter()
            .flatten()
            .map(|plane| (plane.image.raw, plane.sender.is_none()))
    }

    pub(crate) fn is_kept_by(&self, opened: &Rc<Opened>) -> bool {
        Rc::ptr_eq(&self.pipelines.opened, opened)
    }

    fn of(
        pipelines: &Rc<Pipelines>,
        first: Plane,
        of_colour: Option<Plane>,
        bits: Option<u32>,
    ) -> Result<Self> {
        static LAST_NUMBER: AtomicU64 = AtomicU64::new(1 << 63);

        let mut texture = Self {
            number: LAST_NUMBER.fetch_add(1, Ordering::Relaxed),
            filled: Cell::default(),
            set: vk::DescriptorSet::null(),
            sets: vk::DescriptorPool::null(),
            first,
            of_colour,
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
            descriptor_count: 2,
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

        let of_colour = self.of_colour.as_ref().unwrap_or(&self.first);
        let seen = [&self.first, of_colour].map(|plane| {
            [vk::DescriptorImageInfo {
                sampler: self.pipelines.sampler,
                image_view: plane.image.view,
                image_layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            }]
        });
        let writes = [0, 1].map(|binding| {
            vk::WriteDescriptorSet::default()
                .dst_set(self.set)
                .dst_binding(binding)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .image_info(&seen[binding as usize])
        });

        unsafe { raw.update_descriptor_sets(&writes, &[]) };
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
