use vde_core::Size;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pixel {
    Bgrx,
    Bgra,
    Xrgb210,
    RgbaF16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corners {
    Bt709,
    DisplayP3,
    Bt2020,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    Srgb,
    Pq,
    Linear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Matrix {
    Rgb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Range {
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colours {
    pub corners: Corners,
    pub curve: Curve,
    pub matrix: Matrix,
    pub range: Range,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    pub pixel: Pixel,
    pub colours: Colours,
    pub modifiers: Vec<u64>,
    pub is_in_memory: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub size: Size,
    pub looks: Vec<Look>,
    pub at_most_a_second: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nits {
    pub white: u32,
    pub brightest: u32,
}

impl Pixel {
    pub const fn bytes(self) -> u8 {
        match self {
            Self::Bgrx | Self::Bgra | Self::Xrgb210 => 4,
            Self::RgbaF16 => 8,
        }
    }

    pub(crate) const fn number(self) -> u32 {
        match self {
            Self::Bgrx => 8,
            Self::Bgra => 12,
            Self::RgbaF16 => 78,
            Self::Xrgb210 => 80,
        }
    }

    pub(crate) fn of(number: u32) -> Option<Self> {
        [Self::Bgrx, Self::Bgra, Self::Xrgb210, Self::RgbaF16]
            .into_iter()
            .find(|pixel| pixel.number() == number)
    }
}

impl Corners {
    pub(crate) const fn number(self) -> u32 {
        match self {
            Self::Bt709 => 1,
            Self::Bt2020 => 7,
            Self::DisplayP3 => 11,
        }
    }

    pub(crate) fn of(number: u32) -> Option<Self> {
        [Self::Bt709, Self::DisplayP3, Self::Bt2020]
            .into_iter()
            .find(|corners| corners.number() == number)
    }
}

impl Curve {
    pub(crate) const fn number(self) -> u32 {
        match self {
            Self::Linear => 1,
            Self::Srgb => 7,
            Self::Pq => 14,
        }
    }

    pub(crate) fn of(number: u32) -> Option<Self> {
        [Self::Srgb, Self::Pq, Self::Linear]
            .into_iter()
            .find(|curve| curve.number() == number)
    }
}

impl Matrix {
    pub(crate) const fn number(self) -> u32 {
        match self {
            Self::Rgb => 1,
        }
    }

    pub(crate) fn of(number: u32) -> Option<Self> {
        [Self::Rgb]
            .into_iter()
            .find(|matrix| matrix.number() == number)
    }
}

impl Range {
    pub(crate) const fn number(self) -> u32 {
        match self {
            Self::Full => 1,
        }
    }

    pub(crate) fn of(number: u32) -> Option<Self> {
        [Self::Full]
            .into_iter()
            .find(|range| range.number() == number)
    }
}

impl Colours {
    pub const SRGB: Self = Self::of_rgb(Corners::Bt709, Curve::Srgb);
    pub const P3: Self = Self::of_rgb(Corners::DisplayP3, Curve::Srgb);
    pub const LINEAR: Self = Self::of_rgb(Corners::Bt2020, Curve::Linear);
    pub const PQ: Self = Self::of_rgb(Corners::Bt2020, Curve::Pq);

    const fn of_rgb(corners: Corners, curve: Curve) -> Self {
        Self {
            corners,
            curve,
            matrix: Matrix::Rgb,
            range: Range::Full,
        }
    }
}

impl Offer {
    pub fn look(&self, pixel: Pixel, colours: Colours) -> Option<&Look> {
        self.looks
            .iter()
            .find(|look| look.pixel == pixel && look.colours == colours)
    }
}
