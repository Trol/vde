const FIRST: char = '~';
const SECOND: char = '^';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Light,
    MediumLight,
    Medium,
    MediumDark,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tones {
    Both(Tone),
    Each(Tone, Tone),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takes {
    Nothing,
    One,
    Two,
}

impl Tone {
    pub const ALL: [Self; 5] = [
        Self::Light,
        Self::MediumLight,
        Self::Medium,
        Self::MediumDark,
        Self::Dark,
    ];

    pub const fn modifier(self) -> char {
        match self {
            Self::Light => '\u{1f3fb}',
            Self::MediumLight => '\u{1f3fc}',
            Self::Medium => '\u{1f3fd}',
            Self::MediumDark => '\u{1f3fe}',
            Self::Dark => '\u{1f3ff}',
        }
    }

    pub fn of(modifier: char) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|tone| tone.modifier() == modifier)
    }
}

impl Tones {
    pub fn of(first: Tone, second: Tone) -> Self {
        if first == second {
            Self::Both(first)
        } else {
            Self::Each(first, second)
        }
    }

    pub const fn first(self) -> Tone {
        match self {
            Self::Both(tone) | Self::Each(tone, _) => tone,
        }
    }

    pub const fn second(self) -> Tone {
        match self {
            Self::Both(tone) | Self::Each(_, tone) => tone,
        }
    }
}

pub fn filled(pattern: &str, tones: Tones) -> String {
    pattern
        .chars()
        .map(|letter| match letter {
            FIRST => tones.first().modifier(),
            SECOND => tones.second().modifier(),
            _ => letter,
        })
        .collect()
}

pub(crate) fn read_from(pattern: &str, text: &str) -> Option<Tones> {
    let mut letters = text.chars();
    let mut first = None;
    let mut second = None;

    for expected in pattern.chars() {
        let letter = letters.next()?;
        let place = match expected {
            FIRST => &mut first,
            SECOND => &mut second,
            _ if expected == letter => continue,
            _ => return None,
        };
        let tone = Tone::of(letter)?;

        if place.replace(tone).is_some_and(|before| before != tone) {
            return None;
        }
    }

    let first = first?;

    letters
        .next()
        .is_none()
        .then(|| Tones::of(first, second.unwrap_or(first)))
}

#[cfg(test)]
mod tests {
    use super::{Tone, Tones, filled, read_from};

    #[test]
    fn what_is_put_into_a_pattern_is_read_out_of_it_again() {
        let tones = Tones::Each(Tone::Light, Tone::Dark);
        let worn = filled("a~b^c", tones);

        assert_eq!(worn, "a\u{1f3fb}b\u{1f3ff}c");
        assert_eq!(read_from("a~b^c", &worn), Some(tones));
        assert_eq!(read_from("a~b~c", &worn), None);
        assert_eq!(read_from("a~b^", &worn), None);
        assert_eq!(read_from("a~b^cd", &worn), None);
    }
}
