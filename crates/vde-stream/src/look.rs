use vde_core::Size;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pixel {
    Bgrx,
    Bgra,
    Xrgb210,
    RgbaF16,
    Nv12,
    P010,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corners {
    Bt709,
    DisplayP3,
    Bt2020,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    Bt709,
    Srgb,
    Pq,
    Linear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Matrix {
    Rgb,
    Bt709,
    Bt2020,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Range {
    Full,
    Limited,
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
    const ALL: [Self; 6] = [
        Self::Bgrx,
        Self::Bgra,
        Self::Xrgb210,
        Self::RgbaF16,
        Self::Nv12,
        Self::P010,
    ];

    pub const fn bytes(self) -> Option<u8> {
        match self {
            Self::Bgrx | Self::Bgra | Self::Xrgb210 => Some(4),
            Self::RgbaF16 => Some(8),
            Self::Nv12 | Self::P010 => None,
        }
    }

    pub const fn is_in_yuv(self) -> bool {
        matches!(self, Self::Nv12 | Self::P010)
    }

    pub const fn planes(self) -> u8 {
        if self.is_in_yuv() { 2 } else { 1 }
    }

    pub const fn fits(self, size: Size) -> Size {
        if self.is_in_yuv() { size.even() } else { size }
    }

    pub(crate) const fn number(self) -> u32 {
        match self {
            Self::Bgrx => 8,
            Self::Bgra => 12,
            Self::Nv12 => 23,
            Self::P010 => 62,
            Self::RgbaF16 => 78,
            Self::Xrgb210 => 80,
        }
    }

    pub(crate) fn of(number: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|pixel| pixel.number() == number)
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
            Self::Bt709 => 5,
            Self::Srgb => 7,
            Self::Pq => 14,
        }
    }

    pub(crate) fn of(number: u32) -> Option<Self> {
        [Self::Bt709, Self::Srgb, Self::Pq, Self::Linear]
            .into_iter()
            .find(|curve| curve.number() == number)
    }
}

impl Matrix {
    pub(crate) const fn number(self) -> u32 {
        match self {
            Self::Rgb => 1,
            Self::Bt709 => 3,
            Self::Bt2020 => 6,
        }
    }

    pub(crate) fn of(number: u32) -> Option<Self> {
        [Self::Rgb, Self::Bt709, Self::Bt2020]
            .into_iter()
            .find(|matrix| matrix.number() == number)
    }
}

impl Range {
    pub(crate) const fn number(self) -> u32 {
        match self {
            Self::Full => 1,
            Self::Limited => 2,
        }
    }

    pub(crate) fn of(number: u32) -> Option<Self> {
        [Self::Full, Self::Limited]
            .into_iter()
            .find(|range| range.number() == number)
    }
}

impl Colours {
    pub const SRGB: Self = Self::of_rgb(Corners::Bt709, Curve::Srgb);
    pub const P3: Self = Self::of_rgb(Corners::DisplayP3, Curve::Srgb);
    pub const LINEAR: Self = Self::of_rgb(Corners::Bt2020, Curve::Linear);
    pub const PQ: Self = Self::of_rgb(Corners::Bt2020, Curve::Pq);
    pub const FILM: Self = Self {
        corners: Corners::Bt709,
        curve: Curve::Bt709,
        matrix: Matrix::Bt709,
        range: Range::Limited,
    };
    pub const FILM_IN_PQ: Self = Self {
        corners: Corners::Bt2020,
        curve: Curve::Pq,
        matrix: Matrix::Bt2020,
        range: Range::Limited,
    };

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
