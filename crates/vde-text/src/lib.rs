#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum Weight {
    #[default]
    Regular,
    Bold,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Style {
    pub height: u16,
    pub weight: Weight,
}

impl Style {
    pub const BODY: Self = Self {
        height: 20,
        weight: Weight::Regular,
    };
    pub const TITLE: Self = Self {
        height: 28,
        weight: Weight::Bold,
    };
}

pub trait Ruler {
    fn width_of(&self, text: &str, style: Style) -> i32;
}
