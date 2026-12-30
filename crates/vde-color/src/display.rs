use crate::{
    matrix::Matrix,
    primaries::{Chromaticity, Primaries},
    transfer::Transfer,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    pub primaries: Primaries,
    pub transfer: Transfer,
}

impl Display {
    pub const SRGB: Self = Self {
        primaries: Primaries::BT709,
        transfer: Transfer::Srgb,
    };

    pub fn told([red, green, blue, white]: [Chromaticity; 4], gamma: Option<f64>) -> Option<Self> {
        let primaries = Primaries {
            red,
            green,
            blue,
            white,
        };

        primaries.are_plausible().then_some(Self {
            primaries,
            transfer: gamma.map_or(Transfer::Srgb, Transfer::Gamma),
        })
    }

    pub fn correction(&self) -> Option<Matrix> {
        Primaries::WORKING.conversion_to(&self.primaries)
    }
}
