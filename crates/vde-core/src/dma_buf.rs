use std::os::fd::OwnedFd;

use crate::geometry::Size;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceNumber {
    pub major: u32,
    pub minor: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlaneLayout {
    pub offset: u32,
    pub stride: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub format: u32,
    pub modifier: u64,
    pub planes: u32,
}

#[derive(Debug)]
pub struct DmaBuf {
    pub memory: OwnedFd,
    pub size: Size,
    pub format: u32,
    pub modifier: u64,
    pub planes: Vec<PlaneLayout>,
}

impl DeviceNumber {
    pub const fn of(number: u64) -> Self {
        Self {
            major: ((number >> 8) & 0xfff | (number >> 32) & 0xffff_f000) as u32,
            minor: (number & 0xff | (number >> 12) & 0xffff_ff00) as u32,
        }
    }
}

impl DmaBuf {
    pub const ARGB8888: u32 = u32::from_le_bytes(*b"AR24");
    pub const XRGB8888: u32 = u32::from_le_bytes(*b"XR24");
    pub const LINEAR: u64 = 0;
}

#[cfg(test)]
mod tests {
    use super::DeviceNumber;

    #[test]
    fn a_device_is_known_by_the_two_halves_of_its_number() {
        for (number, major, minor) in [
            (0xe201, 226, 1),
            (0xe280, 226, 128),
            (0x0000_1000_1234_5678, 0x1456, 0x12378),
        ] {
            assert_eq!(DeviceNumber::of(number), DeviceNumber { major, minor });
        }
    }
}
