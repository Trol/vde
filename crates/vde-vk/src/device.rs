use std::{ffi::CStr, rc::Rc};

use ash::{ext, khr, vk};
use vde_core::{DmaBuf, Layout, Size};

use crate::{
    adapter::{Adapter, Extension},
    error::{Error, Op, Result},
    instance::Loaded,
    memory::{Drawn, Image},
};

pub(crate) const SHOWN: vk::Format = vk::Format::B8G8R8A8_UNORM;
pub(crate) const SHOWN_DEEP: vk::Format = vk::Format::A2R10G10B10_UNORM_PACK32;
pub(crate) const USE_OF_SHOWN: vk::ImageUsageFlags = vk::ImageUsageFlags::from_raw(
    vk::ImageUsageFlags::COLOR_ATTACHMENT.as_raw() | vk::ImageUsageFlags::TRANSFER_SRC.as_raw(),
);

pub(crate) const USE_OF_PAPER: vk::ImageUsageFlags = USE_OF_SHOWN;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Depth {
    #[default]
    Eight,
    Ten,
}

struct Shared {
    format: vk::Format,
    usage: vk::ImageUsageFlags,
    features: vk::FormatFeatureFlags,
    external: vk::ExternalMemoryFeatureFlags,
}

impl Depth {
    pub(crate) const fn format(self) -> vk::Format {
        match self {
            Self::Eight => SHOWN,
            Self::Ten => SHOWN_DEEP,
        }
    }

    pub(crate) const fn code(self) -> u32 {
        match self {
            Self::Eight => DmaBuf::XRGB8888,
            Self::Ten => DmaBuf::XRGB2101010,
        }
    }

    const fn to_show(self) -> Shared {
        Shared {
            format: self.format(),
            usage: USE_OF_SHOWN,
            features: vk::FormatFeatureFlags::COLOR_ATTACHMENT,
            external: vk::ExternalMemoryFeatureFlags::EXPORTABLE,
        }
    }
}

pub(crate) struct Opened {
    pub raw: ash::Device,
    pub queue: vk::Queue,
    pub family: u32,
    pub memory_fd: khr::external_memory_fd::Device,
    pub semaphore_fd: khr::external_semaphore_fd::Device,
    pub drm_modifier: ext::image_drm_format_modifier::Device,
    physical: vk::PhysicalDevice,
    memory: vk::PhysicalDeviceMemoryProperties,
    loaded: Rc<Loaded>,
}

impl Opened {
    pub fn allocated(
        &self,
        needs: vk::MemoryRequirements,
        wanted: &[vk::MemoryPropertyFlags],
        asked: vk::MemoryAllocateInfo<'_>,
    ) -> Result<vk::DeviceMemory> {
        let kinds = self.memory.memory_types_as_slice();
        let (index, _) = wanted
            .iter()
            .find_map(|wanted| {
                (0..).zip(kinds).find(|(index, kind)| {
                    needs.memory_type_bits & 1 << index != 0
                        && kind.property_flags.contains(*wanted)
                })
            })
            .ok_or(Error::NoMemoryType)?;
        let asked = asked.allocation_size(needs.size).memory_type_index(index);

        unsafe { self.raw.allocate_memory(&asked, None) }.map_err(Op::Allocating.failed())
    }

    pub fn longest_side_of_an_image(&self) -> u32 {
        unsafe {
            self.loaded
                .raw
                .get_physical_device_properties(self.physical)
        }
        .limits
        .max_image_dimension2_d
    }

    pub fn planes_of(&self, depth: Depth, modifier: u64) -> Option<u32> {
        self.told_modifiers(&depth.to_show())
            .into_iter()
            .find(|told| told.drm_format_modifier == modifier)
            .map(|told| told.drm_format_modifier_plane_count)
    }

    pub fn can_export(&self, depth: Depth, modifier: u64, size: vk::Extent2D) -> bool {
        self.shares(&depth.to_show(), modifier, size)
    }

    fn shares(&self, shared: &Shared, modifier: u64, size: vk::Extent2D) -> bool {
        let mut external = vk::PhysicalDeviceExternalImageFormatInfo::default()
            .handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
        let mut laid_out = vk::PhysicalDeviceImageDrmFormatModifierInfoEXT::default()
            .drm_format_modifier(modifier)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);

        let asked = vk::PhysicalDeviceImageFormatInfo2::default()
            .format(shared.format)
            .ty(vk::ImageType::TYPE_2D)
            .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
            .usage(shared.usage)
            .push_next(&mut external)
            .push_next(&mut laid_out);
        let mut exported = vk::ExternalImageFormatProperties::default();

        let mut told = vk::ImageFormatProperties2::default().push_next(&mut exported);

        let answered = unsafe {
            self.loaded
                .raw
                .get_physical_device_image_format_properties2(self.physical, &asked, &mut told)
        };
        let most = told.image_format_properties.max_extent;

        answered.is_ok()
            && most.width >= size.width
            && most.height >= size.height
            && exported
                .external_memory_properties
                .external_memory_features
                .contains(shared.external)
    }

    fn told_modifiers(&self, shared: &Shared) -> Vec<vk::DrmFormatModifierPropertiesEXT> {
        let ask = |list: &mut vk::DrmFormatModifierPropertiesListEXT<'_>| {
            let mut told = vk::FormatProperties2::default().push_next(list);

            unsafe {
                self.loaded.raw.get_physical_device_format_properties2(
                    self.physical,
                    shared.format,
                    &mut told,
                );
            }
        };
        let mut counted = vk::DrmFormatModifierPropertiesListEXT::default();

        ask(&mut counted);

        let mut found = vec![
            vk::DrmFormatModifierPropertiesEXT::default();
            counted.drm_format_modifier_count as usize
        ];

        let mut listed = vk::DrmFormatModifierPropertiesListEXT::default()
            .drm_format_modifier_properties(&mut found);

        ask(&mut listed);

        let written = listed.drm_format_modifier_count as usize;

        found.truncate(written);
        found.retain(|told| {
            told.drm_format_modifier_tiling_features
                .contains(shared.features)
        });
        found
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        unsafe {
            let _ = self.raw.device_wait_idle();

            self.raw.destroy_device(None);
        }
    }
}

#[derive(Clone)]
pub struct Device {
    pub(crate) opened: Rc<Opened>,
}

impl Device {
    pub(crate) fn open(
        loaded: &Rc<Loaded>,
        physical: vk::PhysicalDevice,
        adapter: &Adapter,
    ) -> Result<Self> {
        let families = unsafe {
            loaded
                .raw
                .get_physical_device_queue_family_properties(physical)
        };
        let (family, _) = (0..)
            .zip(&families)
            .find(|(_, told)| told.queue_flags.contains(vk::QueueFlags::GRAPHICS))
            .ok_or_else(|| Error::NoQueue {
                name: adapter.name.clone(),
            })?;

        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&[1.0])];
        let extensions = Extension::NEEDED.map(Extension::name).map(CStr::as_ptr);
        let mut features = vk::PhysicalDeviceVulkan13Features::default()
            .dynamic_rendering(true)
            .synchronization2(true);

        let asked = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_extension_names(&extensions)
            .push_next(&mut features);

        let raw = unsafe { loaded.raw.create_device(physical, &asked, None) }
            .map_err(Op::CreatingTheDevice.failed())?;

        Ok(Self {
            opened: Rc::new(Opened {
                queue: unsafe { raw.get_device_queue(family, 0) },
                family,
                memory_fd: khr::external_memory_fd::Device::new(&loaded.raw, &raw),
                semaphore_fd: khr::external_semaphore_fd::Device::new(&loaded.raw, &raw),
                drm_modifier: ext::image_drm_format_modifier::Device::new(&loaded.raw, &raw),
                physical,
                memory: unsafe { loaded.raw.get_physical_device_memory_properties(physical) },
                loaded: Rc::clone(loaded),
                raw,
            }),
        })
    }

    pub fn modifiers(&self, size: Size, depth: Depth) -> Result<Vec<u64>> {
        let extent = extent_of(size)?;

        Ok(self
            .opened
            .told_modifiers(&depth.to_show())
            .into_iter()
            .map(|told| told.drm_format_modifier)
            .filter(|modifier| self.opened.can_export(depth, *modifier, extent))
            .collect())
    }

    pub fn lent(&self, size: Size, depth: Depth, modifiers: &[u64]) -> Result<DmaBuf> {
        Image::to_show(&self.opened, extent_of(size)?, modifiers, depth)?.exported(size, depth)
    }

    pub fn layouts(&self) -> Vec<Layout> {
        self.layouts_for(
            vk::ImageUsageFlags::SAMPLED,
            vk::FormatFeatureFlags::SAMPLED_IMAGE,
        )
    }

    pub fn layouts_to_draw_on(&self) -> Vec<Layout> {
        let mut layouts = self.layouts_for(USE_OF_PAPER, vk::FormatFeatureFlags::COLOR_ATTACHMENT);

        layouts.retain(|layout| {
            Drawn::ALL
                .iter()
                .any(|drawn| drawn.code == layout.format && drawn.format == SHOWN)
        });
        layouts
    }

    fn layouts_for(
        &self,
        usage: vk::ImageUsageFlags,
        features: vk::FormatFeatureFlags,
    ) -> Vec<Layout> {
        const SMALLEST: vk::Extent2D = vk::Extent2D {
            width: 1,
            height: 1,
        };

        Drawn::ALL
            .iter()
            .flat_map(|drawn| {
                let shared = Shared {
                    format: drawn.format,
                    usage,
                    features,
                    external: vk::ExternalMemoryFeatureFlags::IMPORTABLE,
                };

                self.opened
                    .told_modifiers(&shared)
                    .into_iter()
                    .filter(move |told| {
                        self.opened
                            .shares(&shared, told.drm_format_modifier, SMALLEST)
                    })
                    .map(|told| Layout {
                        format: drawn.code,
                        modifier: told.drm_format_modifier,
                        planes: told.drm_format_modifier_plane_count,
                    })
            })
            .collect()
    }
}

pub(crate) fn extent_of(size: Size) -> Result<vk::Extent2D> {
    match (u32::try_from(size.width), u32::try_from(size.height)) {
        (Ok(width @ 1..), Ok(height @ 1..)) => Ok(vk::Extent2D { width, height }),
        _ => Err(Error::NoSuchSize {
            width: size.width,
            height: size.height,
        }),
    }
}
