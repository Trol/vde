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

impl DmaBuf {
    pub const XRGB8888: u32 = u32::from_le_bytes(*b"XR24");
    pub const LINEAR: u64 = 0;
}
