use serde::Deserialize;
use vde_core::Rgba;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Appearance {
    #[default]
    Dark,
    Light,
}

impl Appearance {
    pub const fn other(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub ground: Rgba,
    pub raised: Rgba,
    pub ink: Rgba,
    pub accent: Rgba,
    pub on_accent: Rgba,
    pub corner: u16,
}

impl Theme {
    pub const fn of(appearance: Appearance) -> Self {
        const CORNER: u16 = 8;

        match appearance {
            Appearance::Dark => Self {
                ground: Rgba::opaque(0x16, 0x18, 0x1d),
                raised: Rgba::opaque(0x23, 0x26, 0x2e),
                ink: Rgba::opaque(0xe8, 0xea, 0xf0),
                accent: Rgba::opaque(0x7a, 0xa2, 0xf7),
                on_accent: Rgba::opaque(0x10, 0x14, 0x1f),
                corner: CORNER,
            },
            Appearance::Light => Self {
                ground: Rgba::opaque(0xf6, 0xf7, 0xf9),
                raised: Rgba::opaque(0xff, 0xff, 0xff),
                ink: Rgba::opaque(0x1b, 0x1e, 0x25),
                accent: Rgba::opaque(0x2f, 0x5f, 0xd0),
                on_accent: Rgba::opaque(0xff, 0xff, 0xff),
                corner: CORNER,
            },
        }
    }
}
