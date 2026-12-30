use vde_core::Rgb;

use crate::{
    Accent, Appearance, Wear,
    oklch::Oklch,
    wear::{apart, contrast, legible},
};

const LETTER: f32 = 4.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CodeColours {
    pub comment: Rgb,
    pub string: Rgb,
    pub escape: Rgb,
    pub number: Rgb,
    pub keyword: Rgb,
    pub kind: Rgb,
    pub constant: Rgb,
    pub function: Rgb,
    pub attribute: Rgb,
    pub key: Rgb,
    pub operator: Rgb,
    pub heading: Rgb,
    pub emphasis: Rgb,
    pub link: Rgb,
    pub added: Rgb,
    pub removed: Rgb,
}

impl CodeColours {
    #[must_use]
    pub fn of(wear: &Wear) -> Self {
        const ALIKE: f32 = 50.0;

        let is_dark = contrast(Rgb::new(255, 255, 255), wear.ground)
            > contrast(Rgb::new(0, 0, 0), wear.ground);
        let look = if is_dark {
            Appearance::Dark
        } else {
            Appearance::Light
        };
        let read = |colour| legible(colour, wear.ground, LETTER);

        let of = |accent: Accent| read(accent.seen_in(look, None));
        let keyword = if Oklch::from(wear.accent_ink).is_grey() {
            of(Accent::Purple)
        } else {
            read(wear.accent_ink)
        };

        let unlike_a_keyword = |wanted, otherwise| {
            let colour = of(wanted);

            if apart(colour, keyword) < ALIKE {
                of(otherwise)
            } else {
                colour
            }
        };
        let function = unlike_a_keyword(Accent::Blue, Accent::Purple);
        let attribute = unlike_a_keyword(Accent::Yellow, Accent::Orange);

        Self {
            comment: read(wear.dim),
            string: unlike_a_keyword(Accent::Green, Accent::Teal),
            escape: unlike_a_keyword(Accent::Pink, Accent::Orange),
            number: unlike_a_keyword(Accent::Orange, Accent::Red),
            keyword,
            kind: unlike_a_keyword(Accent::Teal, Accent::Yellow),
            constant: unlike_a_keyword(Accent::Orange, Accent::Pink),
            function,
            attribute,
            key: unlike_a_keyword(Accent::Blue, Accent::Teal),
            operator: read(wear.faint),
            heading: keyword,
            emphasis: unlike_a_keyword(Accent::Pink, Accent::Yellow),
            link: function,
            added: read(wear.success),
            removed: read(wear.danger),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::CodeColours;
    use crate::{
        Accent, Appearance, Theme, Wear,
        wear::{apart, contrast},
    };

    const LOOKS: [Appearance; 2] = [Appearance::Dark, Appearance::Light];

    #[test]
    fn every_colour_of_a_program_is_read_on_the_ground_whatever_the_accent() {
        for look in LOOKS {
            for (name, accent) in Accent::READY {
                let wear = Wear::of(Theme::of(look).with_accent(accent.seen_in(look, None)));
                let colours = CodeColours::of(&wear);

                for (what, colour) in [
                    ("comment", colours.comment),
                    ("string", colours.string),
                    ("escape", colours.escape),
                    ("number", colours.number),
                    ("keyword", colours.keyword),
                    ("type", colours.kind),
                    ("constant", colours.constant),
                    ("function", colours.function),
                    ("attribute", colours.attribute),
                    ("key", colours.key),
                    ("operator", colours.operator),
                    ("emphasis", colours.emphasis),
                    ("added", colours.added),
                    ("removed", colours.removed),
                ] {
                    let found = contrast(colour, wear.ground);

                    assert!(found >= 4.5, "{look:?} {name}: {what} has {found}");
                }
            }
        }
    }

    #[test]
    fn what_stands_side_by_side_is_told_apart_whatever_the_accent() {
        for look in LOOKS {
            for (name, accent) in Accent::READY {
                let wear = Wear::of(Theme::of(look).with_accent(accent.seen_in(look, None)));
                let colours = CodeColours::of(&wear);

                let beside = [
                    ("plain", wear.text),
                    ("comment", colours.comment),
                    ("string", colours.string),
                    ("keyword", colours.keyword),
                ];

                for (at, (one, first)) in beside.iter().enumerate() {
                    for (other, second) in &beside[at + 1..] {
                        let found = apart(*first, *second);

                        assert!(found >= 40.0, "{look:?} {name}: {one} and {other}, {found}");
                    }
                }

                assert!(
                    apart(colours.keyword, colours.function) >= 40.0,
                    "{look:?} {name}"
                );
            }
        }
    }

    #[test]
    fn dark_and_light_have_colours_of_their_own() {
        let [dark, light] = LOOKS.map(|look| CodeColours::of(&Wear::of(Theme::of(look))));

        assert_ne!(dark.string, light.string);
        assert_ne!(dark.number, light.number);
        assert_ne!(dark.comment, light.comment);
    }
}
