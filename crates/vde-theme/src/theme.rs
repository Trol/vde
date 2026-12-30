use serde::{Deserialize, Serialize};
use vde_core::Rgb;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Appearance {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Theme {
    pub background: Rgb,
    pub foreground: Rgb,
    pub accent: Rgb,
    pub faint: Rgb,
    pub danger: Rgb,
    pub warning: Rgb,
    pub success: Rgb,
    pub info: Rgb,
}

impl Appearance {
    pub const fn other(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

impl Theme {
    pub const fn of(appearance: Appearance) -> Self {
        match appearance {
            Appearance::Dark => Self {
                background: Rgb::new(0x0f, 0x0f, 0x11),
                foreground: Rgb::new(0xdc, 0xdc, 0xe0),
                accent: Rgb::new(0xc4, 0xa7, 0xe7),
                faint: Rgb::new(0x6e, 0x6e, 0x7a),
                danger: Rgb::new(0xe5, 0x73, 0x7f),
                warning: Rgb::new(0xe0, 0xb8, 0x72),
                success: Rgb::new(0x8f, 0xc9, 0x8b),
                info: Rgb::new(0x7e, 0xa6, 0xe0),
            },
            Appearance::Light => Self {
                background: Rgb::new(0xfa, 0xfa, 0xfb),
                foreground: Rgb::new(0x26, 0x26, 0x2b),
                accent: Rgb::new(0x7a, 0x4f, 0xb5),
                faint: Rgb::new(0x55, 0x55, 0x5f),
                danger: Rgb::new(0xb3, 0x30, 0x3f),
                warning: Rgb::new(0x8a, 0x5d, 0x00),
                success: Rgb::new(0x2f, 0x7a, 0x34),
                info: Rgb::new(0x25, 0x59, 0xa8),
            },
        }
    }
}

impl From<&Theme> for Theme {
    fn from(theme: &Theme) -> Self {
        *theme
    }
}
