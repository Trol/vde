use std::{fmt, rc::Rc};

use ash::vk;
use vde_core::{DmaBuf, Size};

use crate::{
    device::{Opened, extent_of},
    error::{Error, Op, Result},
    memory::{Image, InTwoPlanes, described, extent_of_the_colour, external, file_of, told_of},
};

struct Kept {
    raw: vk::DeviceMemory,
    opened: Rc<Opened>,
}

pub struct Parted {
    pub(crate) planes: [Image; 2],
    pub(crate) written: &'static InTwoPlanes,
    size: Size,
    from: [u64; 2],
    memory: Option<Kept>,
}

impl Parted {
    pub(crate) fn to_lend(
        opened: &Rc<Opened>,
        size: Size,
        format: u32,
        modifiers: &[u64],
    ) -> Result<Self> {
        const ALL: vk::ImageAspectFlags = vk::ImageAspectFlags::MEMORY_PLANE_0_EXT;

        let written = InTwoPlanes::of_code(format).ok_or(Error::Format { format })?;
        let extent = extent_of(size)?;
        let extent_of_colour = extent_of_the_colour(extent)?;

        if modifiers.is_empty() {
            return Err(Error::NoCommonLayout);
        }

        let bare = |at: usize, extent, modifiers: &[u64]| {
            let mut external = external();
            let mut laid_out = vk::ImageDrmFormatModifierListCreateInfoEXT::default()
                .drm_format_modifiers(modifiers);

            let asked = described(extent)
                .format(written.planes[at])
                .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
                .usage(vk::ImageUsageFlags::STORAGE)
                .push_next(&mut external)
                .push_next(&mut laid_out);

            Image::bare(opened, extent, &asked)
        };
        let light = bare(0, extent, modifiers)?;

        let colour = bare(1, extent_of_colour, &[light.modifier()?])?;

        let needs = [light.needs(), colour.needs()];
        let from = [
            0,
            after(
                needs[0].size,
                light.laid_out(ALL).row_pitch,
                needs[1].alignment,
            ),
        ];

        let mut exported = vk::ExportMemoryAllocateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);

        let memory = opened.allocated(
            vk::MemoryRequirements {
                size: from[1] + needs[1].size,
                alignment: needs[0].alignment.max(needs[1].alignment),
                memory_type_bits: needs[0].memory_type_bits & needs[1].memory_type_bits,
            },
            &[
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
                vk::MemoryPropertyFlags::empty(),
            ],
            vk::MemoryAllocateInfo::default().push_next(&mut exported),
        )?;

        let mut parted = Self {
            planes: [light, colour],
            written,
            size,
            from,
            memory: Some(Kept {
                raw: memory,
                opened: Rc::clone(opened),
            }),
        };

        for ((plane, format), from) in parted.planes.iter_mut().zip(written.planes).zip(from) {
            unsafe { opened.raw.bind_image_memory(plane.raw, memory, from) }
                .map_err(Op::CreatingAnImage.failed())?;
            plane.look(format, vk::ComponentSwizzle::IDENTITY)?;
        }

        Ok(parted)
    }

    #[cfg(any(test, feature = "stand-ins"))]
    pub(crate) const fn apart(
        planes: [Image; 2],
        written: &'static InTwoPlanes,
        size: Size,
    ) -> Self {
        Self {
            planes,
            written,
            size,
            from: [0; 2],
            memory: None,
        }
    }

    pub const fn size(&self) -> Size {
        self.size
    }

    pub fn exported(&self) -> Result<DmaBuf> {
        const ALL: vk::ImageAspectFlags = vk::ImageAspectFlags::MEMORY_PLANE_0_EXT;

        let memory = self.memory.as_ref().ok_or(Error::NotOpenedToShare)?;

        Ok(DmaBuf {
            memory: file_of(&memory.opened, memory.raw)?,
            memory_of_colour: None,
            size: self.size,
            format: self.written.code,
            modifier: self.planes[0].modifier()?,
            planes: self
                .planes
                .iter()
                .zip(self.from)
                .map(|(plane, from)| told_of(plane.laid_out(ALL), from))
                .collect::<Result<_>>()?,
        })
    }
}

impl fmt::Debug for Parted {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Parted")
            .field("size", &self.size)
            .field("format", &self.written.code)
            .finish_non_exhaustive()
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        unsafe { self.opened.raw.free_memory(self.raw, None) };
    }
}

fn after(length: u64, stride: u64, alignment: u64) -> u64 {
    let (stride, alignment) = (stride.max(1), alignment.max(1));

    let step = stride / common(stride, alignment) * alignment;

    length.next_multiple_of(step)
}

const fn common(one: u64, other: u64) -> u64 {
    if other == 0 {
        one
    } else {
        common(other, one % other)
    }
}

#[cfg(test)]
mod tests {
    use super::after;

    #[test]
    fn the_colour_begins_with_a_whole_row_where_the_gpu_can_put_it() {
        for (length, stride, alignment, from) in [
            (1920 * 1080, 1920, 4096, 2_088_960),
            (2048 * 1088, 2048, 4096, 2048 * 1088),
            (2048 * 1081, 2048, 4096, 2048 * 1082),
            (64 * 3, 64, 1, 64 * 3),
        ] {
            assert_eq!(after(length, stride, alignment), from);
            assert!(from.is_multiple_of(stride) && from.is_multiple_of(alignment));
        }
    }
}
