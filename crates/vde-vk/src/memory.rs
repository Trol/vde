use std::{
    os::fd::{FromRawFd, OwnedFd},
    ptr::NonNull,
    rc::Rc,
    slice,
};

use ash::vk;
use vde_core::{DmaBuf, PlaneLayout, Size};

use crate::{
    device::{Opened, SHOWN, USE_OF_SHOWN},
    error::{Error, Op, Result},
};

pub(crate) const LIGHT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;
pub(crate) const WHOLE: vk::ImageSubresourceRange = vk::ImageSubresourceRange {
    aspect_mask: vk::ImageAspectFlags::COLOR,
    base_mip_level: 0,
    level_count: 1,
    base_array_layer: 0,
    layer_count: 1,
};
const WRITTEN_BY_US: vk::MemoryPropertyFlags = vk::MemoryPropertyFlags::from_raw(
    vk::MemoryPropertyFlags::HOST_VISIBLE.as_raw()
        | vk::MemoryPropertyFlags::HOST_COHERENT.as_raw(),
);
const CLOSE_TO_THE_GPU: vk::MemoryPropertyFlags = vk::MemoryPropertyFlags::from_raw(
    WRITTEN_BY_US.as_raw() | vk::MemoryPropertyFlags::DEVICE_LOCAL.as_raw(),
);
const READ_BY_US: vk::MemoryPropertyFlags = vk::MemoryPropertyFlags::from_raw(
    WRITTEN_BY_US.as_raw() | vk::MemoryPropertyFlags::HOST_CACHED.as_raw(),
);
const PLANES: [vk::ImageAspectFlags; 4] = [
    vk::ImageAspectFlags::MEMORY_PLANE_0_EXT,
    vk::ImageAspectFlags::MEMORY_PLANE_1_EXT,
    vk::ImageAspectFlags::MEMORY_PLANE_2_EXT,
    vk::ImageAspectFlags::MEMORY_PLANE_3_EXT,
];

pub(crate) struct Image {
    pub raw: vk::Image,
    pub view: vk::ImageView,
    pub extent: vk::Extent2D,
    memory: vk::DeviceMemory,
    opened: Rc<Opened>,
}

impl Image {
    pub fn of_light(opened: &Rc<Opened>, extent: vk::Extent2D) -> Result<Self> {
        let asked = described(extent)
            .format(LIGHT)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED);

        Self::created(
            opened,
            extent,
            asked,
            vk::MemoryAllocateInfo::default(),
            vk::ComponentSwizzle::IDENTITY,
        )
    }

    pub fn of_a_picture(
        opened: &Rc<Opened>,
        extent: vk::Extent2D,
        has_alpha: bool,
    ) -> Result<Self> {
        let asked = described(extent)
            .format(SHOWN)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED);
        let alpha = if has_alpha {
            vk::ComponentSwizzle::IDENTITY
        } else {
            vk::ComponentSwizzle::ONE
        };

        Self::created(
            opened,
            extent,
            asked,
            vk::MemoryAllocateInfo::default(),
            alpha,
        )
    }

    pub fn to_show(opened: &Rc<Opened>, extent: vk::Extent2D, modifiers: &[u64]) -> Result<Self> {
        let modifiers: Vec<u64> = modifiers
            .iter()
            .copied()
            .filter(|modifier| opened.can_export(*modifier, extent))
            .collect();

        if modifiers.is_empty() {
            return Err(Error::NoCommonLayout);
        }

        let mut external = vk::ExternalMemoryImageCreateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
        let mut laid_out =
            vk::ImageDrmFormatModifierListCreateInfoEXT::default().drm_format_modifiers(&modifiers);
        let mut exported = vk::ExportMemoryAllocateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
        let asked = described(extent)
            .format(SHOWN)
            .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
            .usage(USE_OF_SHOWN)
            .push_next(&mut external)
            .push_next(&mut laid_out);

        Self::created(
            opened,
            extent,
            asked,
            vk::MemoryAllocateInfo::default().push_next(&mut exported),
            vk::ComponentSwizzle::IDENTITY,
        )
    }

    pub fn exported(&self, size: Size) -> Result<DmaBuf> {
        let failed = Op::ExportingAnImage;
        let mut told = vk::ImageDrmFormatModifierPropertiesEXT::default();

        unsafe {
            self.opened
                .drm_modifier
                .get_image_drm_format_modifier_properties(self.raw, &mut told)
        }
        .map_err(failed.failed())?;

        let modifier = told.drm_format_modifier;
        let count = self
            .opened
            .planes_of(modifier)
            .ok_or(Error::NoCommonLayout)?;
        let planes = PLANES
            .into_iter()
            .take(count as usize)
            .map(|aspect| {
                let plane = vk::ImageSubresource::default().aspect_mask(aspect);
                let laid_out = unsafe {
                    self.opened
                        .raw
                        .get_image_subresource_layout(self.raw, plane)
                };

                match (laid_out.offset.try_into(), laid_out.row_pitch.try_into()) {
                    (Ok(offset), Ok(stride)) => Ok(PlaneLayout { offset, stride }),
                    _ => Err(Error::NoCommonLayout),
                }
            })
            .collect::<Result<_>>()?;

        let asked = vk::MemoryGetFdInfoKHR::default()
            .memory(self.memory)
            .handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
        let memory = unsafe { self.opened.memory_fd.get_memory_fd(&asked) }
            .map(|raw| unsafe { OwnedFd::from_raw_fd(raw) })
            .map_err(failed.failed())?;

        Ok(DmaBuf {
            memory,
            size,
            format: DmaBuf::XRGB8888,
            modifier,
            planes,
        })
    }

    fn created(
        opened: &Rc<Opened>,
        extent: vk::Extent2D,
        asked: vk::ImageCreateInfo<'_>,
        backed: vk::MemoryAllocateInfo<'_>,
        alpha: vk::ComponentSwizzle,
    ) -> Result<Self> {
        let failed = Op::CreatingAnImage;
        let longest = opened.longest_side_of_an_image();

        if extent.width > longest || extent.height > longest {
            return Err(Error::TooLarge { longest });
        }

        let raw = unsafe { opened.raw.create_image(&asked, None) }.map_err(failed.failed())?;
        let mut image = Self {
            raw,
            view: vk::ImageView::null(),
            extent,
            memory: vk::DeviceMemory::null(),
            opened: Rc::clone(opened),
        };

        let needs = unsafe { opened.raw.get_image_memory_requirements(raw) };
        let mut alone = vk::MemoryDedicatedAllocateInfo::default().image(raw);

        image.memory = opened.allocated(
            needs,
            &[
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
                vk::MemoryPropertyFlags::empty(),
            ],
            backed.push_next(&mut alone),
        )?;

        unsafe { opened.raw.bind_image_memory(raw, image.memory, 0) }.map_err(failed.failed())?;

        let viewed = vk::ImageViewCreateInfo::default()
            .image(raw)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(asked.format)
            .components(vk::ComponentMapping::default().a(alpha))
            .subresource_range(WHOLE);

        image.view =
            unsafe { opened.raw.create_image_view(&viewed, None) }.map_err(failed.failed())?;

        Ok(image)
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        unsafe {
            self.opened.raw.destroy_image_view(self.view, None);
            self.opened.raw.destroy_image(self.raw, None);
            self.opened.raw.free_memory(self.memory, None);
        }
    }
}

fn described(extent: vk::Extent2D) -> vk::ImageCreateInfo<'static> {
    vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .extent(extent.into())
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum For {
    Quads,
    Sending,
    ReadingBack,
}

pub(crate) struct Mapped {
    pub raw: vk::Buffer,
    pub length: usize,
    memory: vk::DeviceMemory,
    at: NonNull<u8>,
    opened: Rc<Opened>,
}

impl Mapped {
    pub fn of(opened: &Rc<Opened>, length: usize, purpose: For) -> Result<Self> {
        let failed = Op::CreatingABuffer;
        let (usage, wanted) = match purpose {
            For::Quads => (
                vk::BufferUsageFlags::STORAGE_BUFFER,
                [CLOSE_TO_THE_GPU, WRITTEN_BY_US],
            ),
            For::Sending => (vk::BufferUsageFlags::TRANSFER_SRC, [WRITTEN_BY_US; 2]),
            For::ReadingBack => (
                vk::BufferUsageFlags::TRANSFER_DST,
                [READ_BY_US, WRITTEN_BY_US],
            ),
        };
        let asked = vk::BufferCreateInfo::default()
            .size(length as u64)
            .usage(usage);

        let raw = unsafe { opened.raw.create_buffer(&asked, None) }.map_err(failed.failed())?;
        let mut mapped = Self {
            raw,
            length,
            memory: vk::DeviceMemory::null(),
            at: NonNull::dangling(),
            opened: Rc::clone(opened),
        };

        let needs = unsafe { opened.raw.get_buffer_memory_requirements(raw) };

        mapped.memory = opened.allocated(needs, &wanted, vk::MemoryAllocateInfo::default())?;

        unsafe { opened.raw.bind_buffer_memory(raw, mapped.memory, 0) }.map_err(failed.failed())?;

        let at = unsafe {
            opened.raw.map_memory(
                mapped.memory,
                0,
                vk::WHOLE_SIZE,
                vk::MemoryMapFlags::empty(),
            )
        }
        .map_err(failed.failed())?;

        mapped.at = NonNull::new(at.cast())
            .ok_or_else(|| failed.failed()(vk::Result::ERROR_MEMORY_MAP_FAILED))?;

        unsafe { mapped.at.write_bytes(0, length) };
        Ok(mapped)
    }

    pub fn write<T: Copy>(&mut self, values: &[T]) {
        assert!(size_of_val(values) <= self.length);

        unsafe {
            self.at
                .cast::<T>()
                .copy_from_nonoverlapping(NonNull::from(values).cast(), values.len());
        }
    }

    pub fn bytes_mut(&mut self) -> &mut [u8] {
        unsafe { slice::from_raw_parts_mut(self.at.as_ptr(), self.length) }
    }

    pub fn bytes(&self) -> &[u8] {
        unsafe { slice::from_raw_parts(self.at.as_ptr(), self.length) }
    }
}

impl Drop for Mapped {
    fn drop(&mut self) {
        unsafe {
            self.opened.raw.destroy_buffer(self.raw, None);
            self.opened.raw.free_memory(self.memory, None);
        }
    }
}
