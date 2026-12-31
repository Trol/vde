use std::ffi::CStr;

use ash::{ext, khr, prelude::VkResult, vk};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Priority {
    #[default]
    Ordinary,
    High,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Ordinary,
    High,
    NotPermitted,
    NotOffered,
    Refused,
}

impl Standing {
    pub const fn asked(self) -> Priority {
        match self {
            Self::Ordinary => Priority::Ordinary,
            Self::High | Self::NotPermitted | Self::NotOffered | Self::Refused => Priority::High,
        }
    }
}

pub(crate) fn raising_extension(is_offered: impl Fn(&CStr) -> bool) -> Option<&'static CStr> {
    [khr::global_priority::NAME, ext::global_priority::NAME]
        .into_iter()
        .find(|name| is_offered(name))
}

pub(crate) fn made_at<T>(
    asked: Priority,
    raising: Option<&'static CStr>,
    mut create: impl FnMut(Option<&'static CStr>) -> VkResult<T>,
) -> VkResult<(T, Standing)> {
    let standing = match (asked, raising) {
        (Priority::Ordinary, _) => Standing::Ordinary,
        (Priority::High, None) => Standing::NotOffered,

        (Priority::High, Some(extension)) => match create(Some(extension)) {
            Ok(made) => return Ok((made, Standing::High)),
            Err(vk::Result::ERROR_NOT_PERMITTED_KHR) => Standing::NotPermitted,
            Err(vk::Result::ERROR_INITIALIZATION_FAILED) => Standing::Refused,
            Err(error) => return Err(error),
        },
    };

    Ok((create(None)?, standing))
}

#[cfg(test)]
mod tests {
    use std::ffi::CStr;

    use ash::{ext, khr, prelude::VkResult, vk};

    use super::{Priority, Standing, made_at, raising_extension};

    type Tried = (VkResult<((), Standing)>, Vec<Option<&'static CStr>>);

    fn tried(asked: Priority, raising: Option<&'static CStr>, at_high: VkResult<()>) -> Tried {
        let mut tries = Vec::new();

        let made = made_at(asked, raising, |extension| {
            tries.push(extension);
            extension.map_or(Ok(()), |_| at_high)
        });

        (made, tries)
    }

    #[test]
    fn a_high_priority_is_asked_for_where_it_is_offered() {
        let name = khr::global_priority::NAME;

        let (made, tries) = tried(Priority::High, Some(name), Ok(()));

        assert_eq!(made, Ok(((), Standing::High)));
        assert_eq!(tries, [Some(name)]);
    }

    #[test]
    fn a_refused_priority_is_done_without() {
        let name = ext::global_priority::NAME;

        for (refusal, standing) in [
            (vk::Result::ERROR_NOT_PERMITTED_KHR, Standing::NotPermitted),
            (vk::Result::ERROR_INITIALIZATION_FAILED, Standing::Refused),
        ] {
            let (made, tries) = tried(Priority::High, Some(name), Err(refusal));

            assert_eq!(made, Ok(((), standing)));
            assert_eq!(tries, [Some(name), None]);
        }
    }

    #[test]
    fn another_failure_is_not_tried_again() {
        let name = khr::global_priority::NAME;

        let (made, tries) = tried(
            Priority::High,
            Some(name),
            Err(vk::Result::ERROR_DEVICE_LOST),
        );

        assert_eq!(made, Err(vk::Result::ERROR_DEVICE_LOST));
        assert_eq!(tries, [Some(name)]);
    }

    #[test]
    fn nothing_is_asked_for_where_nothing_is_offered_or_wanted() {
        let (made, tries) = tried(Priority::High, None, Ok(()));

        assert_eq!(made, Ok(((), Standing::NotOffered)));
        assert_eq!(tries, [None]);

        let (made, tries) = tried(Priority::Ordinary, Some(khr::global_priority::NAME), Ok(()));

        assert_eq!(made, Ok(((), Standing::Ordinary)));
        assert_eq!(tries, [None]);
    }

    #[test]
    fn the_newer_name_is_taken_before_the_older() {
        let newer = khr::global_priority::NAME;
        let older = ext::global_priority::NAME;

        assert_eq!(raising_extension(|_| true), Some(newer));
        assert_eq!(raising_extension(|name| name == older), Some(older));
        assert_eq!(raising_extension(|_| false), None);
    }
}
