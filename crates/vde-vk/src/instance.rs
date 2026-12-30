use std::ffi::CStr;

use ash::{Entry, vk};

use crate::{
    adapter::{Adapter, Extension, Kind},
    error::{Error, Op, Result},
    version::{BASELINE, Version},
};

const NAME: &CStr = c"vde";
const BEFORE_VERSIONS_COULD_BE_ASKED: u32 = vk::API_VERSION_1_0;

pub struct Instance {
    raw: ash::Instance,
    _loader: Entry,
}

impl Instance {
    pub fn open() -> Result<Self> {
        let loader = unsafe { Entry::load() }.map_err(|source| Error::LoaderMissing {
            source: Box::new(source),
        })?;
        let offered = unsafe { loader.try_enumerate_instance_version() }
            .map_err(Op::AskingTheLoaderItsVersion.failed())?
            .unwrap_or(BEFORE_VERSIONS_COULD_BE_ASKED);
        let found = Version::unpacked(offered);

        if found < BASELINE {
            return Err(Error::LoaderTooOld {
                found,
                needed: BASELINE,
            });
        }

        let application = vk::ApplicationInfo::default()
            .application_name(NAME)
            .engine_name(NAME)
            .api_version(BASELINE.packed());
        let asked = vk::InstanceCreateInfo::default().application_info(&application);
        let raw = unsafe { loader.create_instance(&asked, None) }
            .map_err(Op::CreatingTheInstance.failed())?;

        Ok(Self {
            raw,
            _loader: loader,
        })
    }

    pub fn adapters(&self) -> Result<Vec<Adapter>> {
        unsafe { self.raw.enumerate_physical_devices() }
            .map_err(Op::ListingDevices.failed())?
            .into_iter()
            .map(|device| self.adapter(device))
            .collect()
    }

    fn adapter(&self, device: vk::PhysicalDevice) -> Result<Adapter> {
        let properties = unsafe { self.raw.get_physical_device_properties(device) };
        let offered = unsafe { self.raw.enumerate_device_extension_properties(device) }
            .map_err(Op::ListingExtensions.failed())?;

        let is_offered = |wanted: &Extension| {
            offered
                .iter()
                .any(|offered| offered.extension_name_as_c_str() == Ok(wanted.name()))
        };

        Ok(Adapter {
            name: properties
                .device_name_as_c_str()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            kind: Kind::of(properties.device_type),
            version: Version::unpacked(properties.api_version),
            missing: Extension::NEEDED
                .into_iter()
                .filter(|wanted| !is_offered(wanted))
                .collect(),
        })
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe { self.raw.destroy_instance(None) };
    }
}
