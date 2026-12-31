use std::{ffi::CStr, fmt};

use ash::{ext, khr, vk};
use vde_core::DeviceNumber;

use crate::version::{BASELINE, Version};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Discrete,
    Integrated,
    Virtual,
    Software,
    Other,
}

impl Kind {
    pub(crate) const fn of(kind: vk::PhysicalDeviceType) -> Self {
        match kind {
            vk::PhysicalDeviceType::DISCRETE_GPU => Self::Discrete,
            vk::PhysicalDeviceType::INTEGRATED_GPU => Self::Integrated,
            vk::PhysicalDeviceType::VIRTUAL_GPU => Self::Virtual,
            vk::PhysicalDeviceType::CPU => Self::Software,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extension {
    DmaBuf,
    DrmModifiers,
    ExternalMemory,
    ExternalSemaphore,
    ForeignQueues,
    DrmNode,
}

impl Extension {
    pub const TO_DRAW: [Self; 0] = [];
    pub const TO_SHOW: [Self; 6] = [
        Self::DmaBuf,
        Self::DrmModifiers,
        Self::ExternalMemory,
        Self::ExternalSemaphore,
        Self::ForeignQueues,
        Self::DrmNode,
    ];

    pub(crate) const fn name(self) -> &'static CStr {
        match self {
            Self::DmaBuf => ext::external_memory_dma_buf::NAME,
            Self::DrmModifiers => ext::image_drm_format_modifier::NAME,
            Self::ExternalMemory => khr::external_memory_fd::NAME,
            Self::ExternalSemaphore => khr::external_semaphore_fd::NAME,
            Self::ForeignQueues => ext::queue_family_foreign::NAME,
            Self::DrmNode => ext::physical_device_drm::NAME,
        }
    }
}

impl fmt::Display for Extension {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.name().to_string_lossy())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adapter {
    pub name: String,
    pub kind: Kind,
    pub version: Version,
    pub missing: Vec<Extension>,
    pub uuid: [u8; vk::UUID_SIZE],
    pub card: Option<DeviceNumber>,
    pub render: Option<DeviceNumber>,
    pub driver: String,
}

impl Adapter {
    pub fn can_draw(&self) -> bool {
        self.version >= BASELINE
    }

    pub fn can_draw_the_desktop(&self) -> bool {
        self.can_draw() && self.missing.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::{Adapter, Extension, Kind};
    use crate::version::{BASELINE, Version};

    #[test]
    fn an_adapter_draws_the_desktop_with_the_baseline_and_every_extension() {
        let able = Adapter {
            name: "able".to_owned(),
            kind: Kind::Integrated,
            version: BASELINE,
            missing: Vec::new(),
            uuid: [0; 16],
            card: None,
            render: None,
            driver: String::new(),
        };
        let old = Adapter {
            version: Version { major: 1, minor: 2 },
            ..able.clone()
        };
        let lacking = Adapter {
            missing: vec![Extension::DrmModifiers],
            ..able.clone()
        };

        assert!(able.can_draw() && able.can_draw_the_desktop());
        assert!(!old.can_draw() && !old.can_draw_the_desktop());
        assert!(lacking.can_draw() && !lacking.can_draw_the_desktop());
    }
}
