use std::{
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TabletId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct About {
    pub id: TabletId,
    pub name: String,
    pub bus: u16,
    pub vendor: u16,
    pub product: u16,
    pub group: String,
    pub path: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tablet {
    pub about: About,
    pub is_a_screen: bool,
    pub millimetres: Option<(f64, f64)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PadShape {
    pub about: About,
    pub buttons: u32,
    pub rings: u32,
    pub strips: u32,
    pub dials: u32,
    pub modes: u32,
    pub mode: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TabletDevice {
    Tablet(Tablet),
    Pad(PadShape),
}

impl TabletId {
    pub fn next() -> Self {
        static LAST: AtomicU32 = AtomicU32::new(0);

        Self(LAST.fetch_add(1, Ordering::Relaxed) + 1)
    }
}

impl About {
    pub fn is_built_in(&self) -> bool {
        const RS232: u16 = 0x13;
        const I2C: u16 = 0x18;
        const SPI: u16 = 0x1c;
        const RMI: u16 = 0x1d;

        matches!(self.bus, RS232 | I2C | SPI | RMI)
    }
}

impl TabletDevice {
    pub const fn about(&self) -> &About {
        match self {
            Self::Tablet(tablet) => &tablet.about,
            Self::Pad(pad) => &pad.about,
        }
    }
}

pub(crate) fn group_of(physical_path: &str) -> &str {
    physical_path
        .rsplit_once('/')
        .filter(|(_, last)| last.starts_with("input"))
        .map_or(physical_path, |(before, _)| before)
}

#[cfg(test)]
mod tests {
    use super::group_of;

    #[test]
    fn the_pen_and_the_pad_of_one_tablet_are_found_by_where_they_are_plugged_in() {
        assert_eq!(group_of("usb-0000:00:14.0-1/input0"), "usb-0000:00:14.0-1");
        assert_eq!(group_of("usb-0000:00:14.0-1/input1"), "usb-0000:00:14.0-1");
        assert_eq!(group_of("i2c-WCOM0042:00"), "i2c-WCOM0042:00");
        assert_eq!(group_of(""), "");
    }
}
