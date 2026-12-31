use std::{array, sync::Arc};

use crate::{calibration::Calibration, described::Signal};

pub const ENCODING_POINTS: usize = 256;
pub(crate) const GAMMA_OF_A_REFERENCE_DISPLAY: f64 = 2.2;
const LIGHT_POINTS: usize = 1024;
const ALMOST_STRAIGHT: f64 = 2.4;
const HALVINGS: usize = 40;
const PQ_PEAK_NITS: f64 = 10_000.0;
const PQ_M1: f64 = 2610.0 / 16384.0;
const PQ_M2: f64 = 2523.0 / 4096.0 * 128.0;
const PQ_C1: f64 = 3424.0 / 4096.0;
const PQ_C2: f64 = 2413.0 / 4096.0 * 32.0;
const PQ_C3: f64 = 2392.0 / 4096.0 * 32.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Transfer {
    Srgb,
    Gamma(f64),
    Pq { white_nits: f64 },
    Linear,
    Table(Arc<Encoding>),
}

#[derive(Debug, PartialEq)]
pub struct Encoding {
    signals: [[u16; ENCODING_POINTS]; 3],
    lights: [[u16; LIGHT_POINTS]; 3],
    said: Signal,
}

impl Transfer {
    pub const REFERENCE: Self = Self::Gamma(GAMMA_OF_A_REFERENCE_DISPLAY);

    pub fn encoded(&self, light: f64) -> f64 {
        self.encoded_in(0, light)
    }

    pub fn encoded_in(&self, channel: usize, light: f64) -> f64 {
        match self {
            Self::Srgb if light <= 0.003_130_8 => light.max(0.0) * 12.92,
            Self::Srgb => 1.055 * light.min(1.0).powf(1.0 / 2.4) - 0.055,
            Self::Gamma(gamma) => light.clamp(0.0, 1.0).powf(1.0 / gamma),
            Self::Pq { white_nits } => pq_encoded(light * white_nits / PQ_PEAK_NITS),
            Self::Linear => light,
            Self::Table(encoding) => encoding.encoded(channel, light),
        }
    }

    pub fn decoded(&self, signal: f64) -> f64 {
        self.decoded_in(0, signal)
    }

    pub fn decoded_in(&self, channel: usize, signal: f64) -> f64 {
        if matches!(self, Self::Linear) {
            return signal;
        }

        let signal = signal.clamp(0.0, 1.0);

        match self {
            Self::Srgb if signal <= 0.040_45 => signal / 12.92,
            Self::Srgb => ((signal + 0.055) / 1.055).powf(2.4),
            Self::Gamma(gamma) => signal.powf(*gamma),
            Self::Pq { white_nits } => pq_decoded(signal) * PQ_PEAK_NITS / white_nits,
            Self::Linear => signal,
            Self::Table(encoding) => encoding.decoded(channel, signal),
        }
    }
}

impl Encoding {
    pub fn of(curve: impl Fn(usize, f64) -> f64, said: Signal) -> Self {
        let signals = array::from_fn(|channel| {
            array::from_fn(|point| {
                let light = light_of_point(point);

                sixteen_bits(first_signal_to_reach(light, |signal| {
                    curve(channel, signal)
                }))
            })
        });
        let lights = array::from_fn(|channel| {
            array::from_fn(|point| {
                sixteen_bits(curve(channel, point as f64 / (LIGHT_POINTS - 1) as f64))
            })
        });

        Self {
            signals,
            lights,
            said,
        }
    }

    pub(crate) fn onto(transfer: &Transfer, said: Signal, calibration: &Calibration) -> Self {
        let signals = array::from_fn(|channel| {
            array::from_fn(|point| {
                let signal = transfer.encoded_in(channel, light_of_point(point));

                sixteen_bits(calibration.applied(channel, signal))
            })
        });
        let lights = array::from_fn(|channel| {
            array::from_fn(|point| {
                let signal = point as f64 / (LIGHT_POINTS - 1) as f64;

                sixteen_bits(transfer.decoded_in(channel, signal))
            })
        });

        Self {
            signals,
            lights,
            said,
        }
    }

    pub const fn signals(&self) -> &[[u16; ENCODING_POINTS]; 3] {
        &self.signals
    }

    pub const fn said(&self) -> Signal {
        self.said
    }

    fn encoded(&self, channel: usize, light: f64) -> f64 {
        let at = light.clamp(0.0, 1.0).powf(1.0 / ALMOST_STRAIGHT);

        between(&self.signals[channel], at)
    }

    fn decoded(&self, channel: usize, signal: f64) -> f64 {
        between(&self.lights[channel], signal)
    }
}

fn light_of_point(point: usize) -> f64 {
    (point as f64 / (ENCODING_POINTS - 1) as f64).powf(ALMOST_STRAIGHT)
}

fn first_signal_to_reach(light: f64, curve: impl Fn(f64) -> f64) -> f64 {
    if curve(0.0) >= light {
        return 0.0;
    }

    let (mut short, mut reaching) = (0.0, 1.0);

    for _ in 0..HALVINGS {
        let middle = (short + reaching) / 2.0;

        if curve(middle) < light {
            short = middle;
        } else {
            reaching = middle;
        }
    }

    reaching
}

fn sixteen_bits(value: f64) -> u16 {
    (value.clamp(0.0, 1.0) * f64::from(u16::MAX)).round() as u16
}

pub(crate) fn between(points: &[u16], at: f64) -> f64 {
    let last = points.len() - 1;
    let at = at.clamp(0.0, 1.0) * last as f64;

    let below = (at.floor() as usize).min(last.saturating_sub(1));
    let [low, high] =
        [below, (below + 1).min(last)].map(|point| f64::from(points[point]) / f64::from(u16::MAX));

    low + (high - low) * (at - below as f64)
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
    use std::sync::Arc;

    use super::{Encoding, Transfer, between, first_signal_to_reach, sixteen_bits};
    use crate::described::Signal;

    fn worst_from_the_exact_inverse(curve: impl Fn(f64) -> f64 + Copy) -> f64 {
        const LOOKED_AT: usize = 40_000;

        let encoding = Transfer::Table(Arc::new(Encoding::of(
            |_, signal| curve(signal),
            Signal::Srgb,
        )));

        (0..=LOOKED_AT)
            .map(|step| {
                let at = step as f64 / LOOKED_AT as f64;

                [at.powf(2.4), at.powi(6)]
                    .map(|light| {
                        (encoding.encoded(light) - first_signal_to_reach(light, curve)).abs()
                    })
                    .into_iter()
                    .fold(0.0, f64::max)
            })
            .fold(0.0, f64::max)
    }

    #[test]
    fn a_table_is_within_half_a_step_of_ten_bits_of_the_exact_inverse() {
        const HALF_A_STEP_OF_TEN_BITS: f64 = 0.5 / 1023.0;

        for tenths in 18..=26 {
            let gamma = f64::from(tenths) / 10.0;
            let worst = worst_from_the_exact_inverse(|signal| signal.powf(gamma));

            assert!(worst < HALF_A_STEP_OF_TEN_BITS, "{gamma}: {worst}");
        }

        let worst = worst_from_the_exact_inverse(|signal| Transfer::Srgb.decoded(signal));

        assert!(worst < HALF_A_STEP_OF_TEN_BITS, "sRGB: {worst}");

        let measured: Vec<u16> = (0..1024)
            .map(|step| {
                let signal = f64::from(step) / 1023.0;
                let light = 0.9 * signal.powf(2.4) + 0.1 * signal;

                sixteen_bits(light)
            })
            .collect();
        let worst = worst_from_the_exact_inverse(|signal| between(&measured, signal));

        assert!(worst < HALF_A_STEP_OF_TEN_BITS, "sampled: {worst}");
    }

    #[test]
    fn a_table_keeps_each_channel_to_its_own_curve() {
        const GAMMAS: [f64; 3] = [1.8, 2.2, 2.6];

        let transfer = Transfer::Table(Arc::new(Encoding::of(
            |channel, signal| signal.powf(GAMMAS[channel]),
            Signal::Srgb,
        )));

        for (channel, gamma) in GAMMAS.into_iter().enumerate() {
            for light in [0.0, 0.001, 0.18, 0.5, 1.0] {
                let signal = transfer.encoded_in(channel, light);

                assert!((signal - f64::powf(light, 1.0 / gamma)).abs() < 1e-3);
                assert!((transfer.decoded_in(channel, signal) - light).abs() < 1e-3);
            }
        }
    }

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
