use std::{ffi::CStr, rc::Rc};

use ash::{ext, khr, vk};
use vde_core::{DmaBuf, Layout, Size};

use crate::{
    adapter::{Adapter, Extension},
    error::{Error, Op, Result},
    instance::Loaded,
    memory::{Drawn, Image, InTwoPlanes, LIGHT},
};

pub(crate) const SHOWN: vk::Format = vk::Format::B8G8R8A8_UNORM;
pub(crate) const SHOWN_DEEP: vk::Format = vk::Format::A2R10G10B10_UNORM_PACK32;
pub(crate) const USE_OF_SHOWN: vk::ImageUsageFlags = vk::ImageUsageFlags::from_raw(
    vk::ImageUsageFlags::COLOR_ATTACHMENT.as_raw() | vk::ImageUsageFlags::TRANSFER_SRC.as_raw(),
);

const TO_FILM: [&CStr; 3] = [
    khr::video_queue::NAME,
    khr::video_encode_queue::NAME,
    khr::video_encode_h264::NAME,
];
pub(crate) const USE_OF_PAPER: vk::ImageUsageFlags = USE_OF_SHOWN;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Depth {
    #[default]
    Eight,
    Ten,
    Half,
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
            Self::Half => LIGHT,
        }
    }

    pub const fn code(self) -> u32 {
        match self {
            Self::Eight => DmaBuf::XRGB8888,
            Self::Ten => DmaBuf::XRGB2101010,
            Self::Half => DmaBuf::XBGR16161616F,
        }
    }

    pub const fn bytes_of_a_pixel(self) -> usize {
        match self {
            Self::Eight | Self::Ten => 4,
            Self::Half => 8,
        }
    }

    pub const fn of_code(code: u32) -> Option<Self> {
        match code {
            DmaBuf::XRGB8888 | DmaBuf::ARGB8888 => Some(Self::Eight),
            DmaBuf::XRGB2101010 | DmaBuf::ARGB2101010 => Some(Self::Ten),
            DmaBuf::XBGR16161616F | DmaBuf::ABGR16161616F => Some(Self::Half),
            _ => None,
        }
    }

    pub(crate) const fn of_vk(format: vk::Format) -> Option<Self> {
        match format {
            SHOWN => Some(Self::Eight),
            SHOWN_DEEP => Some(Self::Ten),
            LIGHT => Some(Self::Half),
            _ => None,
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

pub(crate) struct Films {
    pub queue: vk::Queue,
    pub family: u32,
    pub asks: khr::video_queue::Instance,
    pub codes: khr::video_queue::Device,
    pub encodes: khr::video_encode_queue::Device,
}

pub(crate) struct Sharing {
    pub memory_fd: khr::external_memory_fd::Device,
    pub drm_modifier: ext::image_drm_format_modifier::Device,
}

pub(crate) struct Opened {
    pub raw: ash::Device,
    pub queue: vk::Queue,
    pub family: u32,
    pub films: Option<Films>,
    pub sharing: Option<Sharing>,
    pub semaphore_fd: Option<khr::external_semaphore_fd::Device>,
    pub physical: vk::PhysicalDevice,
    memory: vk::PhysicalDeviceMemoryProperties,
    loaded: Rc<Loaded>,
}

impl Opened {
    pub fn sharing(&self) -> Result<&Sharing> {
        self.sharing.as_ref().ok_or(Error::NotOpenedToShare)
    }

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

enum Open {
    Draw,
    Show,
    Film(u32),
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
        Self::opened(loaded, physical, adapter, Open::Show)
    }

    pub(crate) fn open_to_draw(
        loaded: &Rc<Loaded>,
        physical: vk::PhysicalDevice,
        adapter: &Adapter,
    ) -> Result<Self> {
        Self::opened(loaded, physical, adapter, Open::Draw)
    }

    pub(crate) fn open_to_film(
        loaded: &Rc<Loaded>,
        physical: vk::PhysicalDevice,
        adapter: &Adapter,
    ) -> Result<Self> {
        let films_nothing = || Error::FilmsNothing {
            name: adapter.name.clone(),
        };
        let offered = unsafe { loaded.raw.enumerate_device_extension_properties(physical) }
            .map_err(Op::ListingExtensions.failed())?;
        let is_offered = |wanted: &&CStr| {
            offered
                .iter()
                .any(|offered| offered.extension_name_as_c_str() == Ok(*wanted))
        };

        if !TO_FILM.iter().all(is_offered) {
            return Err(films_nothing());
        }

        let families = families_of(loaded, physical);
        let (family, _) = (0..)
            .zip(&families)
            .find(|(_, told)| told.queue_flags.contains(vk::QueueFlags::VIDEO_ENCODE_KHR))
            .ok_or_else(films_nothing)?;

        Self::opened(loaded, physical, adapter, Open::Film(family))
    }

    fn opened(
        loaded: &Rc<Loaded>,
        physical: vk::PhysicalDevice,
        adapter: &Adapter,
        open: Open,
    ) -> Result<Self> {
        if !adapter.can_draw() {
            return Err(Error::CannotDraw {
                name: adapter.name.clone(),
            });
        }

        let offered = unsafe { loaded.raw.enumerate_device_extension_properties(physical) }
            .map_err(Op::ListingExtensions.failed())?;
        let is_offered = |wanted: &CStr| {
            offered
                .iter()
                .any(|offered| offered.extension_name_as_c_str() == Ok(wanted))
        };
        let (films, wants_sharing) = match open {
            Open::Draw => (None, false),
            Open::Show => (None, true),
            Open::Film(family) => (Some(family), true),
        };

        if wants_sharing && !Extension::TO_SHOW.iter().all(|ext| is_offered(ext.name())) {
            return Err(Error::CannotShare {
                name: adapter.name.clone(),
            });
        }

        let has_semaphore_fd =
            is_offered(Extension::ExternalSemaphore.name()) && can_export_sync_fd(loaded, physical);

        let (family, _) = (0..)
            .zip(&families_of(loaded, physical))
            .find(|(_, told)| told.queue_flags.contains(vk::QueueFlags::GRAPHICS))
            .ok_or_else(|| Error::NoQueue {
                name: adapter.name.clone(),
            })?;

        let queues: Vec<_> = [Some(family), films]
            .into_iter()
            .flatten()
            .map(|family| {
                vk::DeviceQueueCreateInfo::default()
                    .queue_family_index(family)
                    .queue_priorities(&[1.0])
            })
            .collect();
        let mut extensions: Vec<_> = if wants_sharing {
            Extension::TO_SHOW
                .map(Extension::name)
                .into_iter()
                .chain(TO_FILM.into_iter().filter(|_| films.is_some()))
                .map(CStr::as_ptr)
                .collect()
        } else {
            Extension::TO_DRAW
                .map(Extension::name)
                .into_iter()
                .map(CStr::as_ptr)
                .collect()
        };

        if !wants_sharing && has_semaphore_fd {
            extensions.push(Extension::ExternalSemaphore.name().as_ptr());
        }

        let mut features = vk::PhysicalDeviceVulkan13Features::default()
            .dynamic_rendering(true)
            .synchronization2(true);
        let more = vk::PhysicalDeviceFeatures::default()
            .shader_storage_image_extended_formats(films.is_some());

        let asked = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_extension_names(&extensions)
            .enabled_features(&more)
            .push_next(&mut features);

        let raw = unsafe { loaded.raw.create_device(physical, &asked, None) }
            .map_err(Op::CreatingTheDevice.failed())?;

        Ok(Self {
            opened: Rc::new(Opened {
                queue: unsafe { raw.get_device_queue(family, 0) },
                family,
                films: films.map(|family| Films {
                    queue: unsafe { raw.get_device_queue(family, 0) },
                    family,
                    asks: khr::video_queue::Instance::new(&loaded.loader, &loaded.raw),
                    codes: khr::video_queue::Device::new(&loaded.raw, &raw),
                    encodes: khr::video_encode_queue::Device::new(&loaded.raw, &raw),
                }),
                sharing: wants_sharing.then(|| Sharing {
                    memory_fd: khr::external_memory_fd::Device::new(&loaded.raw, &raw),
                    drm_modifier: ext::image_drm_format_modifier::Device::new(&loaded.raw, &raw),
                }),
                semaphore_fd: has_semaphore_fd
                    .then(|| khr::external_semaphore_fd::Device::new(&loaded.raw, &raw)),
                physical,
                memory: unsafe { loaded.raw.get_physical_device_memory_properties(physical) },
                loaded: Rc::clone(loaded),
                raw,
            }),
        })
    }

    pub fn modifiers(&self, size: Size, depth: Depth) -> Result<Vec<u64>> {
        let _ = self.opened.sharing()?;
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
        let mut layouts = self.layouts_for(
            vk::ImageUsageFlags::SAMPLED,
            vk::FormatFeatureFlags::SAMPLED_IMAGE,
        );

        layouts.extend(self.layouts_in_yuv());
        layouts
    }

    fn layouts_in_yuv(&self) -> Vec<Layout> {
        InTwoPlanes::ALL
            .iter()
            .flat_map(|written| {
                let [of_light, of_colour] = written.planes.map(|format| {
                    self.taken_in(&Shared {
                        format,
                        usage: vk::ImageUsageFlags::SAMPLED,
                        features: vk::FormatFeatureFlags::SAMPLED_IMAGE
                            | vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR,
                        external: vk::ExternalMemoryFeatureFlags::IMPORTABLE,
                    })
                });

                taken_by_both(&of_light, &of_colour)
                    .into_iter()
                    .map(|modifier| Layout {
                        format: written.code,
                        modifier,
                        planes: InTwoPlanes::COUNT,
                    })
            })
            .collect()
    }

    pub fn layouts_to_draw_on(&self) -> Vec<Layout> {
        let mut layouts = self.layouts_for(USE_OF_PAPER, vk::FormatFeatureFlags::COLOR_ATTACHMENT);

        layouts.retain(|layout| {
            Drawn::ALL
                .iter()
                .any(|drawn| drawn.code == layout.format && Depth::of_vk(drawn.format).is_some())
        });
        layouts
    }

    fn layouts_for(
        &self,
        usage: vk::ImageUsageFlags,
        features: vk::FormatFeatureFlags,
    ) -> Vec<Layout> {
        Drawn::ALL
            .iter()
            .flat_map(|drawn| {
                self.taken_in(&Shared {
                    format: drawn.format,
                    usage,
                    features,
                    external: vk::ExternalMemoryFeatureFlags::IMPORTABLE,
                })
                .into_iter()
                .map(|told| Layout {
                    format: drawn.code,
                    modifier: told.drm_format_modifier,
                    planes: told.drm_format_modifier_plane_count,
                })
            })
            .collect()
    }

    fn taken_in(&self, shared: &Shared) -> Vec<vk::DrmFormatModifierPropertiesEXT> {
        const SMALLEST: vk::Extent2D = vk::Extent2D {
            width: 1,
            height: 1,
        };

        if self.opened.sharing.is_none() {
            return Vec::new();
        }

        let mut taken = self.opened.told_modifiers(shared);

        taken.retain(|told| {
            self.opened
                .shares(shared, told.drm_format_modifier, SMALLEST)
        });
        taken
    }
}

fn taken_by_both(
    of_light: &[vk::DrmFormatModifierPropertiesEXT],
    of_colour: &[vk::DrmFormatModifierPropertiesEXT],
) -> Vec<u64> {
    let whole =
        |told: &&vk::DrmFormatModifierPropertiesEXT| told.drm_format_modifier_plane_count == 1;

    of_light
        .iter()
        .filter(whole)
        .map(|told| told.drm_format_modifier)
        .filter(move |modifier| {
            of_colour
                .iter()
                .filter(whole)
                .any(|told| told.drm_format_modifier == *modifier)
        })
        .collect()
}

fn can_export_sync_fd(loaded: &Loaded, physical: vk::PhysicalDevice) -> bool {
    let asked = vk::PhysicalDeviceExternalSemaphoreInfo::default()
        .handle_type(vk::ExternalSemaphoreHandleTypeFlags::SYNC_FD);
    let mut told = vk::ExternalSemaphoreProperties::default();

    unsafe {
        loaded
            .raw
            .get_physical_device_external_semaphore_properties(physical, &asked, &mut told);
    }

    told.external_semaphore_features
        .contains(vk::ExternalSemaphoreFeatureFlags::EXPORTABLE)
}

fn families_of(loaded: &Loaded, physical: vk::PhysicalDevice) -> Vec<vk::QueueFamilyProperties> {
    unsafe {
        loaded
            .raw
            .get_physical_device_queue_family_properties(physical)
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

#[cfg(test)]
mod tests {
    use ash::vk;

    use super::taken_by_both;

    #[test]
    fn yuv_is_taken_in_the_layouts_that_both_its_planes_have_without_more_beside_them() {
        let told = |modifier, planes| {
            vk::DrmFormatModifierPropertiesEXT::default()
                .drm_format_modifier(modifier)
                .drm_format_modifier_plane_count(planes)
        };
        let of_light = [told(0, 1), told(1, 1), told(2, 2), told(3, 1)];
        let of_colour = [told(3, 1), told(2, 1), told(1, 2), told(0, 1), told(4, 1)];

        assert_eq!(taken_by_both(&of_light, &of_colour), [0, 3]);
    }
}
