use std::fmt;

use ash::vk;

use crate::Version;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the Vulkan loader could not be loaded")]
    LoaderMissing {
        #[source]
        source: Box<ash::LoadingError>,
    },
    #[error("the Vulkan loader offers {found}, and VDE needs {needed}")]
    LoaderTooOld { found: Version, needed: Version },
    #[error("Vulkan failed while {op}")]
    Vulkan {
        op: Op,
        #[source]
        source: vk::Result,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    AskingTheLoaderItsVersion,
    CreatingTheInstance,
    ListingDevices,
    ListingExtensions,
}

impl Op {
    pub(crate) fn failed(self) -> impl FnOnce(vk::Result) -> Error {
        move |source| Error::Vulkan { op: self, source }
    }
}

impl fmt::Display for Op {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::AskingTheLoaderItsVersion => "asking the loader its version",
            Self::CreatingTheInstance => "creating the instance",
            Self::ListingDevices => "listing devices",
            Self::ListingExtensions => "listing a device's extensions",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
