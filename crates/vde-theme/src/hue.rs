use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Hue {
    Pink,
    Red,
    Orange,
    Gold,
    Lime,
    Green,
    Teal,
    Cyan,
    Blue,
    Indigo,
    Purple,
    Magenta,
}

impl Hue {
    pub const ALL: [Self; 12] = [
        Self::Pink,
        Self::Red,
        Self::Orange,
        Self::Gold,
        Self::Lime,
        Self::Green,
        Self::Teal,
        Self::Cyan,
        Self::Blue,
        Self::Indigo,
        Self::Purple,
        Self::Magenta,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Pink => "pink",
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Gold => "gold",
            Self::Lime => "lime",
            Self::Green => "green",
            Self::Teal => "teal",
            Self::Cyan => "cyan",
            Self::Blue => "blue",
            Self::Indigo => "indigo",
            Self::Purple => "purple",
            Self::Magenta => "magenta",
        }
    }

    pub fn of_a_name(name: &str) -> Self {
        const START: u32 = 0x811c_9dc5;
        const PRIME: u32 = 0x0100_0193;

        let hashed = name
            .bytes()
            .map(|byte| byte.to_ascii_lowercase())
            .fold(START, |hash, byte| {
                (hash ^ u32::from(byte)).wrapping_mul(PRIME)
            });
        let hashed = hashed ^ hashed >> 15;

        Self::ALL[hashed as usize % Self::ALL.len()]
    }

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }
}

#[cfg(test)]
mod tests {
    use super::Hue;

    #[test]
    fn a_name_always_has_the_same_hue_however_it_is_written() {
        assert_eq!(Hue::of_a_name("Box"), Hue::of_a_name("bOX"));
        assert_eq!(Hue::Magenta.next(), Hue::Pink);
    }
}
