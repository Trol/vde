#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DecimalMark {
    #[default]
    Point,
    Comma,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Angles {
    #[default]
    Degrees,
    Radians,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ways {
    pub decimal_mark: DecimalMark,
    pub angles: Angles,
}

impl DecimalMark {
    pub(crate) fn written(self) -> char {
        match self {
            Self::Point => '.',
            Self::Comma => ',',
        }
    }

    pub(crate) fn between_groups(self) -> char {
        match self {
            Self::Point => ',',
            Self::Comma => '.',
        }
    }
}
