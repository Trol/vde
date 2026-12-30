use crate::{
    described::{Described, Nits, Signal},
    matrix::Matrix,
    primaries::{Chromaticity, Primaries},
    transfer::Transfer,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    pub primaries: Primaries,
    pub transfer: Transfer,
    pub most_nits: f64,
    pub least_nits: f64,
    pub panel: Primaries,
}

impl Display {
    pub const SRGB: Self = Self {
        primaries: Primaries::BT709,
        transfer: Transfer::Srgb,
        most_nits: Self::NITS_WITHOUT_HDR,
        least_nits: Self::DARKEST_WITHOUT_HDR,
        panel: Primaries::BT709,
    };
    const NITS_WITHOUT_HDR: f64 = 80.0;
    const DARKEST_WITHOUT_HDR: f64 = 0.2;

    pub const fn hdr(panel: Primaries, white_nits: f64, least_nits: f64, most_nits: f64) -> Self {
        Self {
            primaries: Primaries::BT2020,
            transfer: Transfer::Pq { white_nits },
            most_nits,
            least_nits,
            panel,
        }
    }

    pub fn told([red, green, blue, white]: [Chromaticity; 4], gamma: Option<f64>) -> Option<Self> {
        let primaries = Primaries {
            red,
            green,
            blue,
            white,
        };

        if primaries.are_near(&Primaries::BT709) && gamma.is_none_or(is_the_gamma_of_srgb) {
            return Some(Self::SRGB);
        }

        primaries.are_plausible().then_some(Self {
            primaries,
            transfer: gamma.map_or(Transfer::Srgb, Transfer::Gamma),
            most_nits: Self::NITS_WITHOUT_HDR,
            least_nits: Self::DARKEST_WITHOUT_HDR,
            panel: primaries,
        })
    }

    pub fn correction(&self) -> Option<Matrix> {
        Primaries::WORKING.conversion_to(&self.primaries)
    }

    pub const fn is_hdr(&self) -> bool {
        matches!(self.transfer, Transfer::Pq { .. })
    }

    pub fn room(&self) -> f64 {
        match self.transfer {
            Transfer::Pq { white_nits } => (self.most_nits / white_nits).max(1.0),
            Transfer::Srgb | Transfer::Gamma(_) => 1.0,
        }
    }

    pub fn described(&self) -> Described {
        let signal = match self.transfer {
            Transfer::Srgb => Signal::Srgb,
            Transfer::Gamma(gamma) => Signal::Gamma(gamma),
            Transfer::Pq { .. } => Signal::Pq,
        };
        let usual = signal.usual_nits();

        Described {
            primaries: self.primaries,
            signal,
            nits: match self.transfer {
                Transfer::Pq { white_nits } => Nits {
                    white: white_nits,
                    least: self.least_nits,
                    ..usual
                },
                Transfer::Srgb | Transfer::Gamma(_) => usual,
            },
            brightest: self.is_hdr().then_some(self.most_nits),
            target: self.is_hdr().then_some(self.panel),
        }
    }
}

fn is_the_gamma_of_srgb(gamma: f64) -> bool {
    const USUAL: f64 = 2.2;
    const AS_TOLD: f64 = 0.005;

    (gamma - USUAL).abs() < AS_TOLD
}

#[cfg(test)]
mod tests {
    use super::Display;
    use crate::{Chromaticity, Primaries, Transfer};

    #[test]
    fn a_screen_that_says_srgb_in_the_steps_of_an_edid_is_one() {
        let rounded = |Chromaticity { x, y }| Chromaticity {
            x: (x * 1024.0_f64).round() / 1024.0,
            y: (y * 1024.0_f64).round() / 1024.0,
        };
        let told = |primaries: Primaries| {
            [
                primaries.red,
                primaries.green,
                primaries.blue,
                primaries.white,
            ]
            .map(rounded)
        };

        assert_eq!(
            Display::told(told(Primaries::BT709), Some(2.2)),
            Some(Display::SRGB)
        );

        let steeper = Display::told(told(Primaries::BT709), Some(2.4)).unwrap();
        let wider = Display::told(told(Primaries::DISPLAY_P3), Some(2.2)).unwrap();

        assert_eq!(steeper.transfer, Transfer::Gamma(2.4));
        assert_ne!(wider.primaries, Primaries::BT709);
    }
}
