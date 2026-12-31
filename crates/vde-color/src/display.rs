use crate::{
    described::{Described, Nits, Signal},
    matrix::Matrix,
    primaries::{Chromaticity, Primaries, UNTINTED_KELVIN},
    sight::Filter,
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

    pub const fn srgb(primaries: Primaries) -> Self {
        Self {
            primaries,
            panel: primaries,
            ..Self::SRGB
        }
    }

    pub const fn linear(primaries: Primaries) -> Self {
        Self {
            primaries,
            transfer: Transfer::Linear,
            panel: primaries,
            ..Self::SRGB
        }
    }

    pub const fn pq(primaries: Primaries, white_nits: f64, most_nits: f64) -> Self {
        Self {
            primaries,
            transfer: Transfer::Pq { white_nits },
            most_nits,
            least_nits: 0.0,
            panel: primaries,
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

    pub fn correction_filtered(&self, filter: Filter) -> Option<Matrix> {
        let correction = match filter.sight.helped() {
            Some(helped) => self.correction()? * helped,
            None => self.correction()?,
        };
        let Some(kelvin) = filter.warmth.filter(|kelvin| *kelvin < UNTINTED_KELVIN) else {
            return Some(correction);
        };

        let warmed = correction * Primaries::WORKING.warming(kelvin)?;
        let brightest = warmed
            .applied_to([1.0; 3])
            .into_iter()
            .fold(f64::MIN_POSITIVE, f64::max);

        Some(Matrix::diagonal([brightest.recip(); 3]) * warmed)
    }

    pub fn warm_table(&self, kelvin: f64, length: usize) -> Option<Vec<[u16; 3]>> {
        const FULL: f64 = u16::MAX as f64;

        let gains = self
            .correction_filtered(Filter::warmed(kelvin))?
            .applied_to([1.0; 3])
            .map(|gain| gain.clamp(0.0, 1.0));
        let last = length.saturating_sub(1).max(1) as f64;

        Some(
            (0..length)
                .map(|step| {
                    let light = self.transfer.decoded(step as f64 / last);

                    gains.map(|gain| (self.transfer.encoded(light * gain) * FULL).round() as u16)
                })
                .collect(),
        )
    }

    pub const fn is_hdr(&self) -> bool {
        matches!(self.transfer, Transfer::Pq { .. })
    }

    pub fn room(&self) -> f64 {
        match self.transfer {
            Transfer::Pq { white_nits } => (self.most_nits / white_nits).max(1.0),
            Transfer::Linear => f64::INFINITY,
            Transfer::Srgb | Transfer::Gamma(_) => 1.0,
        }
    }

    pub fn described(&self) -> Described {
        let signal = match self.transfer {
            Transfer::Srgb => Signal::Srgb,
            Transfer::Gamma(gamma) => Signal::Gamma(gamma),
            Transfer::Pq { .. } => Signal::Pq,
            Transfer::Linear => Signal::Linear,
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
                Transfer::Srgb | Transfer::Gamma(_) | Transfer::Linear => usual,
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
    use crate::{Chromaticity, Filter, Primaries, Transfer};

    const WHITE_NITS: f64 = 203.0;
    const LENGTH: usize = 1024;

    fn displays() -> [Display; 3] {
        [
            Display::SRGB,
            Display {
                primaries: Primaries::DISPLAY_P3,
                transfer: Transfer::Gamma(2.4),
                ..Display::SRGB
            },
            Display::hdr(Primaries::DISPLAY_P3, WHITE_NITS, 0.0, 600.0),
        ]
    }

    fn white_on(display: &Display, warmth: Option<f64>) -> [f64; 3] {
        display
            .correction_filtered(Filter {
                warmth,
                ..Filter::default()
            })
            .unwrap()
            .applied_to([1.0; 3])
    }

    #[test]
    fn a_warm_white_keeps_its_red_and_loses_more_blue_than_green_the_warmer_it_is() {
        for display in displays() {
            let [red, green, blue] = white_on(&display, Some(3400.0));
            let [_, warmer_green, warmer_blue] = white_on(&display, Some(2500.0));

            assert!((red - 1.0).abs() < 1e-9, "{display:?} {red}");
            assert!(blue < green && green < 1.0, "{display:?} {green} {blue}");
            assert!(warmer_green < green && warmer_blue < blue);
        }
    }

    #[test]
    fn a_warm_white_has_the_colour_of_a_black_body_of_that_heat_beside_the_usual_white() {
        let [red, green, blue] = white_on(&Display::SRGB, Some(3400.0));

        assert!((red - 1.0).abs() < 1e-9);
        assert!((green - 0.54).abs() < 0.04, "{green}");
        assert!((blue - 0.23).abs() < 0.04, "{blue}");
    }

    #[test]
    fn the_coolest_warmth_changes_nothing() {
        for display in displays() {
            assert_eq!(
                display.correction_filtered(Filter::warmed(6500.0)),
                display.correction()
            );
            assert_eq!(
                display.correction_filtered(Filter::default()),
                display.correction()
            );
        }
    }

    #[test]
    fn a_table_keeps_black_black_and_takes_white_where_the_matrix_takes_it() {
        for display in displays() {
            let table = display.warm_table(3400.0, LENGTH).unwrap();
            let white = match display.transfer {
                Transfer::Pq { .. } => display.transfer.encoded(1.0),
                Transfer::Srgb | Transfer::Gamma(_) | Transfer::Linear => 1.0,
            };
            let at = (white * (LENGTH - 1) as f64).round() as usize;
            let gains = white_on(&display, Some(3400.0));

            assert_eq!(table.len(), LENGTH);
            assert_eq!(table[0], [0; 3], "{display:?}");

            for (found, gain) in table[at].into_iter().zip(gains) {
                let light = display
                    .transfer
                    .decoded(f64::from(found) / f64::from(u16::MAX));
                let as_shown = display.transfer.decoded(at as f64 / (LENGTH - 1) as f64);

                assert!(
                    (light / as_shown - gain).abs() < 2e-3,
                    "{display:?} {light} {as_shown} {gain}"
                );
            }

            assert!(table.is_sorted_by(|before, after| {
                before
                    .iter()
                    .zip(after)
                    .all(|(before, after)| before <= after)
            }));
        }
    }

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

    #[test]
    fn each_way_to_write_a_film_has_its_room_and_corners() {
        let p3 = Display::srgb(Primaries::DISPLAY_P3);
        let linear = Display::linear(Primaries::BT2020);
        let pq = Display::pq(Primaries::BT2020, 203.0, 1000.0);

        assert_eq!(p3.primaries, Primaries::DISPLAY_P3);
        assert_eq!(p3.room(), 1.0);
        assert!(!p3.is_hdr());

        assert_eq!(linear.transfer, Transfer::Linear);
        assert_eq!(linear.room(), f64::INFINITY);
        assert!(!linear.is_hdr());

        assert!(pq.is_hdr());
        assert!((pq.room() - 1000.0 / 203.0).abs() < 1e-9);
    }
}
