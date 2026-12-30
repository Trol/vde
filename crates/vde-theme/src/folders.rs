use vde_core::Rgb;

use crate::oklch::Oklch;

pub const FOLDERS: [(&str, Rgb); 16] = [
    ("Violet", Rgb::new(0x7e, 0x57, 0xc2)),
    ("Indigo", Rgb::new(0x5c, 0x6b, 0xc0)),
    ("Blue", Rgb::new(0x52, 0x94, 0xe2)),
    ("Cyan", Rgb::new(0x00, 0xbc, 0xd4)),
    ("Teal", Rgb::new(0x16, 0xa0, 0x85)),
    ("Green", Rgb::new(0x87, 0xb1, 0x58)),
    ("Yellow", Rgb::new(0xf9, 0xbd, 0x30)),
    ("Orange", Rgb::new(0xee, 0x92, 0x3a)),
    ("Deeporange", Rgb::new(0xeb, 0x66, 0x37)),
    ("Red", Rgb::new(0xe2, 0x52, 0x52)),
    ("Pink", Rgb::new(0xf0, 0x62, 0x92)),
    ("Magenta", Rgb::new(0xca, 0x71, 0xdf)),
    ("Brown", Rgb::new(0xae, 0x8e, 0x6c)),
    ("Grey", Rgb::new(0x8e, 0x8e, 0x8e)),
    ("Bluegrey", Rgb::new(0x60, 0x7d, 0x8b)),
    ("Black", Rgb::new(0x4f, 0x4f, 0x4f)),
];

pub fn folders_like(colour: Rgb) -> &'static str {
    const PALE: f32 = 0.075;
    const NO_COLOUR: &str = "Grey";

    let colour = Oklch::from(colour);

    if colour.is_grey() {
        return NO_COLOUR;
    }

    FOLDERS
        .iter()
        .map(|(name, folder)| (*name, Oklch::from(*folder)))
        .filter(|(_, folder)| folder.chroma > PALE)
        .min_by(|(_, one), (_, other)| {
            colour
                .away_from(one.hue)
                .total_cmp(&colour.away_from(other.hue))
        })
        .map_or(NO_COLOUR, |(name, _)| name)
}

#[cfg(test)]
mod tests {
    use super::folders_like;
    use crate::{Accent, Appearance};

    #[test]
    fn folders_have_the_colour_that_comes_closest_to_the_accent() {
        for appearance in [Appearance::Dark, Appearance::Light] {
            for (accent, folders) in [
                (Accent::Purple, "Violet"),
                (Accent::Blue, "Blue"),
                (Accent::Teal, "Teal"),
                (Accent::Green, "Green"),
                (Accent::Yellow, "Yellow"),
                (Accent::Red, "Red"),
                (Accent::Grey, "Grey"),
            ] {
                let colour = accent.seen_in(appearance, None);

                assert_eq!(folders_like(colour), folders, "{accent} {appearance:?}");
            }
        }
    }
}
