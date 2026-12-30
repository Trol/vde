use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};
use vde_core::Rgb;

use crate::{Appearance, oklch::Oklch, words};

const WALLPAPER: &str = "wallpaper";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub enum Accent {
    #[default]
    Purple,
    Blue,
    Teal,
    Green,
    Yellow,
    Orange,
    Red,
    Pink,
    Grey,
    Own(Rgb),
    Wallpaper,
}

impl Accent {
    pub const READY: [(&str, Self); 9] = [
        ("Purple", Self::Purple),
        ("Blue", Self::Blue),
        ("Teal", Self::Teal),
        ("Green", Self::Green),
        ("Yellow", Self::Yellow),
        ("Orange", Self::Orange),
        ("Red", Self::Red),
        ("Pink", Self::Pink),
        ("Grey", Self::Grey),
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Purple => words::accent_purple(),
            Self::Blue => words::accent_blue(),
            Self::Teal => words::accent_teal(),
            Self::Green => words::accent_green(),
            Self::Yellow => words::accent_yellow(),
            Self::Orange => words::accent_orange(),
            Self::Red => words::accent_red(),
            Self::Pink => words::accent_pink(),
            Self::Grey => words::accent_grey(),
            Self::Own(_) => words::accent_own(),
            Self::Wallpaper => words::accent_wallpaper(),
        }
    }

    pub fn seen_in(self, appearance: Appearance, of_the_wallpaper: Option<Rgb>) -> Rgb {
        let (dark, light) = match self {
            Self::Purple => (Rgb::new(0xc4, 0xa7, 0xe7), Rgb::new(0x7a, 0x4f, 0xb5)),
            Self::Blue => (Rgb::new(0x8f, 0xb8, 0xf5), Rgb::new(0x2a, 0x62, 0xc4)),
            Self::Teal => (Rgb::new(0x7c, 0xd0, 0xca), Rgb::new(0x0b, 0x77, 0x6c)),
            Self::Green => (Rgb::new(0x9c, 0xd3, 0x8e), Rgb::new(0x33, 0x7a, 0x33)),
            Self::Yellow => (Rgb::new(0xe9, 0xd4, 0x7c), Rgb::new(0x86, 0x6a, 0x00)),
            Self::Orange => (Rgb::new(0xf2, 0xb0, 0x7e), Rgb::new(0xb2, 0x57, 0x0c)),
            Self::Red => (Rgb::new(0xf2, 0x93, 0x93), Rgb::new(0xcc, 0x3d, 0x43)),
            Self::Pink => (Rgb::new(0xf2, 0xa6, 0xcd), Rgb::new(0xb5, 0x36, 0x82)),
            Self::Grey => (Rgb::new(0xb8, 0xb8, 0xc4), Rgb::new(0x5c, 0x5c, 0x68)),
            Self::Own(colour) => (colour, colour),

            Self::Wallpaper => {
                return of_the_wallpaper.map_or_else(
                    || Self::Purple.seen_in(appearance, None),
                    |colour| toned(colour, appearance),
                );
            }
        };

        match appearance {
            Appearance::Dark => dark,
            Appearance::Light => light,
        }
    }
}

impl fmt::Display for Accent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Own(colour) => colour.fmt(formatter),

            ready => {
                let name = Self::READY
                    .iter()
                    .find(|(_, accent)| accent == ready)
                    .map_or(WALLPAPER, |(name, _)| name);

                formatter.write_str(&name.to_lowercase())
            }
        }
    }
}

impl FromStr for Accent {
    type Err = vde_core::Error;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let ready = Self::READY
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(text));

        match ready {
            Some((_, accent)) => Ok(*accent),
            None if text == WALLPAPER => Ok(Self::Wallpaper),
            None => text.parse().map(Self::Own),
        }
    }
}

impl TryFrom<String> for Accent {
    type Error = vde_core::Error;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<Accent> for String {
    fn from(accent: Accent) -> Self {
        accent.to_string()
    }
}

fn toned(colour: Rgb, appearance: Appearance) -> Rgb {
    let colour = Oklch::from(colour);
    let (light, most) = match appearance {
        Appearance::Dark => (0.78, 0.11),
        Appearance::Light => (0.52, 0.15),
    };

    Oklch {
        light,
        chroma: colour.chroma.min(most),
        ..colour
    }
    .into()
}

pub fn most_seen_in(pixels: impl IntoIterator<Item = Rgb>) -> Rgb {
    const PARTS: usize = 36;
    const WIDE: f32 = 360.0 / PARTS as f32;
    const LEAST_SHARE: f32 = 0.004;
    const LIVELY: f32 = 0.12;

    let mut weights = [0.0_f32; PARTS];
    let mut count = 0.0_f32;

    for pixel in pixels {
        let colour = Oklch::from(pixel);

        count += 1.0;

        if !colour.is_grey() && (0.2..0.97).contains(&colour.light) {
            weights[(colour.hue / WIDE) as usize % PARTS] += colour.chroma;
        }
    }

    let around = |at: usize| {
        weights[at] * 2.0 + weights[(at + 1) % PARTS] + weights[(at + PARTS - 1) % PARTS]
    };
    let most = (0..PARTS)
        .max_by(|one, other| around(*one).total_cmp(&around(*other)))
        .unwrap_or_default();

    let is_lively = around(most) > count * LEAST_SHARE;

    Oklch {
        light: 0.7,
        chroma: if is_lively { LIVELY } else { 0.0 },
        hue: (most as f32 + 0.5) * WIDE,
    }
    .into()
}

#[cfg(test)]
mod tests {
    use vde_core::Rgb;

    use super::{Accent, most_seen_in};
    use crate::{Appearance, oklch::Oklch};

    #[test]
    fn an_accent_is_written_by_its_name_or_its_colour() {
        for (text, accent) in [
            ("purple", Accent::Purple),
            ("grey", Accent::Grey),
            ("wallpaper", Accent::Wallpaper),
            ("#12ab34", Accent::Own(Rgb::new(0x12, 0xab, 0x34))),
        ] {
            assert_eq!(text.parse::<Accent>().unwrap(), accent);
            assert_eq!(accent.to_string(), text);
        }

        assert!("mauve".parse::<Accent>().is_err());
    }

    #[test]
    fn the_liveliest_colour_of_a_picture_counts_and_not_the_most_common() {
        let night = std::iter::repeat_n(Rgb::new(0x12, 0x12, 0x14), 900);
        let sunset = std::iter::repeat_n(Rgb::new(0xe0, 0x70, 0x30), 100);

        let found = Oklch::from(most_seen_in(night.clone().chain(sunset)));

        assert!(found.away_from(50.0) < 15.0, "{found:?}");
        assert!(Oklch::from(most_seen_in(night)).is_grey());
    }

    #[test]
    fn a_colour_of_the_wallpaper_is_light_on_dark_and_dark_on_light() {
        let sea = Some(Rgb::new(0x10, 0x50, 0x90));
        let light = |appearance| Oklch::from(Accent::Wallpaper.seen_in(appearance, sea)).light;

        assert!(light(Appearance::Dark) > 0.7);
        assert!(light(Appearance::Light) < 0.6);
    }
}
