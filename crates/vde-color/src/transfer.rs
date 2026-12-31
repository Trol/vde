const PQ_PEAK_NITS: f64 = 10_000.0;
const PQ_M1: f64 = 2610.0 / 16384.0;
const PQ_M2: f64 = 2523.0 / 4096.0 * 128.0;
const PQ_C1: f64 = 3424.0 / 4096.0;
const PQ_C2: f64 = 2413.0 / 4096.0 * 32.0;
const PQ_C3: f64 = 2392.0 / 4096.0 * 32.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Transfer {
    Srgb,
    Gamma(f64),
    Pq { white_nits: f64 },
    Linear,
}

impl Transfer {
    pub fn encoded(self, light: f64) -> f64 {
        match self {
            Self::Srgb if light <= 0.003_130_8 => light.max(0.0) * 12.92,
            Self::Srgb => 1.055 * light.min(1.0).powf(1.0 / 2.4) - 0.055,
            Self::Gamma(gamma) => light.clamp(0.0, 1.0).powf(1.0 / gamma),
            Self::Pq { white_nits } => pq_encoded(light * white_nits / PQ_PEAK_NITS),
            Self::Linear => light,
        }
    }

    pub fn decoded(self, signal: f64) -> f64 {
        if matches!(self, Self::Linear) {
            return signal;
        }

        let signal = signal.clamp(0.0, 1.0);

        match self {
            Self::Srgb if signal <= 0.040_45 => signal / 12.92,
            Self::Srgb => ((signal + 0.055) / 1.055).powf(2.4),
            Self::Gamma(gamma) => signal.powf(gamma),
            Self::Pq { white_nits } => pq_decoded(signal) * PQ_PEAK_NITS / white_nits,
            Self::Linear => signal,
        }
    }
}

pub(crate) fn pq_encoded(fraction: f64) -> f64 {
    let powered = fraction.clamp(0.0, 1.0).powf(PQ_M1);

    ((PQ_C1 + PQ_C2 * powered) / (1.0 + PQ_C3 * powered)).powf(PQ_M2)
}

pub(crate) fn pq_decoded(signal: f64) -> f64 {
    let rooted = signal.clamp(0.0, 1.0).powf(1.0 / PQ_M2);
    let powered = (rooted - PQ_C1).max(0.0) / (PQ_C2 - PQ_C3 * rooted);

    powered.powf(1.0 / PQ_M1)
}

#[cfg(test)]
mod tests {
    use super::Transfer;

    #[test]
    fn light_comes_back_from_every_curve_as_it_went_in() {
        let curves = [
            Transfer::Srgb,
            Transfer::Gamma(2.2),
            Transfer::Pq { white_nits: 203.0 },
            Transfer::Linear,
        ];

        for curve in curves {
            for light in [0.0, 0.001, 0.18, 0.5, 1.0] {
                let back = curve.decoded(curve.encoded(light));

                assert!((back - light).abs() < 1e-6, "{curve:?} {light} {back}");
            }
        }

        assert_eq!(Transfer::Linear.encoded(5.0), 5.0);
        assert_eq!(Transfer::Linear.decoded(5.0), 5.0);
        assert_eq!(Transfer::Linear.encoded(-0.25), -0.25);
    }

    #[test]
    fn a_hundred_nits_are_about_half_the_signal_of_pq() {
        let signal = Transfer::Pq { white_nits: 100.0 }.encoded(1.0);

        assert!((signal - 0.508).abs() < 1e-3, "{signal}");
    }
}
