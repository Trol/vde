use std::{array, iter};

use vde_color::{Matrix, Primaries, Transfer};

const STEPS_OF_LIGHT: usize = 1 << 14;
const SRGB_UNDER_D50: Matrix = Matrix([
    [0.436_066, 0.385_147, 0.143_066],
    [0.222_488, 0.716_873, 0.060_608],
    [0.013_916, 0.097_076, 0.714_096],
]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Suits {
    Grey,
    Colour,
    Both,
}

pub(crate) struct Correction {
    suits: Suits,
    light: Box<[[f32; 256]; 3]>,
    matrix: [[f32; 3]; 3],
    signal: Box<[u8; STEPS_OF_LIGHT]>,
}

#[derive(Debug)]
enum Curve {
    Gamma(f64),
    Table(Vec<u16>),
    Parametric {
        gamma: f64,
        scale: f64,
        offset: f64,
        slope: f64,
        from: f64,
        above: f64,
        below: f64,
    },
}

impl Correction {
    pub(crate) fn of_a_profile(profile: &[u8]) -> Option<Self> {
        const HEADER: usize = 128;

        (profile.get(36..40)? == b"acsp" && profile.get(20..24)? == b"XYZ ").then_some(())?;

        match profile.get(16..20)? {
            b"GRAY" => {
                let curve = Curve::of(tag(profile, HEADER, *b"kTRC")?)?;
                let light = lit(|signal| curve.light(signal));

                Self::new([light; 3], Matrix::diagonal([1.0; 3]), Suits::Grey)
            }

            b"RGB " => {
                let colorant = |name| colorant(tag(profile, HEADER, name)?);
                let curve = |name| Curve::of(tag(profile, HEADER, name)?);

                let [red, green, blue] = [
                    colorant(*b"rXYZ")?,
                    colorant(*b"gXYZ")?,
                    colorant(*b"bXYZ")?,
                ];
                let curves = [curve(*b"rTRC")?, curve(*b"gTRC")?, curve(*b"bTRC")?];
                let to_connection = Matrix([0, 1, 2].map(|row| [red[row], green[row], blue[row]]));

                Self::new(
                    curves.map(|curve| lit(|signal| curve.light(signal))),
                    SRGB_UNDER_D50.inverse()? * to_connection,
                    Suits::Colour,
                )
            }

            _ => None,
        }
    }

    pub(crate) fn of_code_points(primaries: u8, transfer: u8) -> Option<Self> {
        const DCI_P3: u8 = 11;

        let primaries = match primaries {
            1 => Primaries::BT709,
            5 => Primaries::PAL,
            6 | 7 => Primaries::NTSC,
            9 => Primaries::BT2020,
            DCI_P3 => Primaries::DCI_P3,
            12 => Primaries::DISPLAY_P3,
            _ => return None,
        };
        let curve = match transfer {
            1 | 6 | 13 | 14 | 15 => Transfer::Srgb,
            4 => Transfer::Gamma(2.2),
            5 => Transfer::Gamma(2.8),
            8 => Transfer::Gamma(1.0),
            _ => return None,
        };

        Self::of_primaries(curve, primaries)
    }

    pub(crate) fn of_gamma_and_primaries(
        encoding_gamma: Option<f64>,
        primaries: Option<Primaries>,
    ) -> Option<Self> {
        const USUAL: f64 = 1.0 / 2.2;
        const NEARLY: f64 = 0.01;

        let curve = match encoding_gamma {
            Some(gamma) if (gamma - USUAL).abs() > NEARLY && gamma > 0.0 => {
                Transfer::Gamma(1.0 / gamma)
            }

            _ => Transfer::Srgb,
        };
        let primaries = primaries
            .filter(Primaries::are_plausible)
            .unwrap_or(Primaries::BT709);

        Self::of_primaries(curve, primaries)
    }

    fn of_primaries(curve: Transfer, primaries: Primaries) -> Option<Self> {
        let matrix = primaries.conversion_to(&Primaries::BT709)?;
        let light = lit(|signal| curve.decoded(signal));

        Self::new([light; 3], matrix, Suits::Both)
    }

    fn new(light: [[f32; 256]; 3], matrix: Matrix, suits: Suits) -> Option<Self> {
        let signal: Box<[u8]> = (0..STEPS_OF_LIGHT)
            .map(|step| {
                let light = step as f64 / (STEPS_OF_LIGHT - 1) as f64;

                (Transfer::Srgb.encoded(light) * 255.0).round() as u8
            })
            .collect();
        let correction = Self {
            suits,
            light: Box::new(light),
            matrix: matrix.0.map(|row| row.map(|part| part as f32)),
            signal: signal.try_into().ok()?,
        };

        (!correction.changes_nothing()).then_some(correction)
    }

    pub(crate) fn suits(&self, grey_samples: bool) -> bool {
        match self.suits {
            Suits::Grey => grey_samples,
            Suits::Colour => !grey_samples,
            Suits::Both => true,
        }
    }

    fn changes_nothing(&self) -> bool {
        const SAMPLED: [u8; 9] = [0, 8, 32, 64, 96, 128, 176, 224, 255];

        let greys = (0..=u8::MAX).map(|grey| [grey; 3]);
        let colours = SAMPLED.into_iter().flat_map(|red| {
            SAMPLED
                .into_iter()
                .flat_map(move |green| SAMPLED.map(|blue| [red, green, blue]))
        });
        let colours = colours.filter(|_| self.suits(false));

        greys.chain(colours).all(|colour| {
            iter::zip(self.corrected(colour), colour).all(|(new, old)| new.abs_diff(old) <= 1)
        })
    }

    #[inline]
    pub(crate) fn corrected(&self, [red, green, blue]: [u8; 3]) -> [u8; 3] {
        const LAST: f32 = (STEPS_OF_LIGHT - 1) as f32;

        let [red, green, blue] = [
            self.light[0][usize::from(red)],
            self.light[1][usize::from(green)],
            self.light[2][usize::from(blue)],
        ];

        self.matrix.map(|[a, b, c]| {
            let light = a * red + b * green + c * blue;
            let step = (light * LAST + 0.5).clamp(0.0, LAST) as usize;

            self.signal[step % STEPS_OF_LIGHT]
        })
    }
}

impl Curve {
    fn of(tag: &[u8]) -> Option<Self> {
        match tag.get(..4)? {
            b"curv" => {
                let count = long(tag, 8)? as usize;
                let values = tag.get(12..12_usize.checked_add(count.checked_mul(2)?)?)?;
                let values: Vec<u16> = values
                    .as_chunks()
                    .0
                    .iter()
                    .map(|value| u16::from_be_bytes(*value))
                    .collect();

                Some(match values[..] {
                    [] => Self::Gamma(1.0),
                    [gamma] => Self::Gamma(f64::from(gamma) / 256.0),
                    _ => Self::Table(values),
                })
            }

            b"para" => {
                let kind = u16::from_be_bytes(tag.get(8..10)?.try_into().ok()?);
                let number = |place: usize| fixed(tag, 12 + place * 4);
                let gamma = number(0)?;

                let (mut scale, mut offset, mut slope) = (1.0, 0.0, 0.0);
                let (mut from, mut above, mut below) = (0.0, 0.0, 0.0);

                if kind >= 1 {
                    (scale, offset) = (number(1)?, number(2)?);
                    from = if scale == 0.0 { 0.0 } else { -offset / scale };
                }

                match kind {
                    0 | 1 => {}
                    2 => {
                        above = number(3)?;
                        below = above;
                    }
                    3 => (slope, from) = (number(3)?, number(4)?),
                    4 => {
                        (slope, from) = (number(3)?, number(4)?);
                        (above, below) = (number(5)?, number(6)?);
                    }
                    _ => return None,
                }

                Some(Self::Parametric {
                    gamma,
                    scale,
                    offset,
                    slope,
                    from,
                    above,
                    below,
                })
            }

            _ => None,
        }
    }

    fn light(&self, signal: f64) -> f64 {
        let light = match self {
            Self::Gamma(gamma) => signal.powf(*gamma),

            Self::Table(values) => {
                let at = signal * (values.len() - 1) as f64;
                let below = at.floor() as usize;
                let above = (below + 1).min(values.len() - 1);
                let [low, high] = [below, above].map(|place| f64::from(values[place]) / 65535.0);

                low + (high - low) * (at - below as f64)
            }

            Self::Parametric {
                gamma,
                scale,
                offset,
                slope,
                from,
                above,
                below,
            } => {
                if signal >= *from {
                    (scale * signal + offset).max(0.0).powf(*gamma) + above
                } else {
                    slope * signal + below
                }
            }
        };

        light.clamp(0.0, 1.0)
    }
}

fn lit(light: impl Fn(f64) -> f64) -> [f32; 256] {
    array::from_fn(|signal| light(signal as f64 / 255.0) as f32)
}

fn long(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        bytes.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn fixed(bytes: &[u8], at: usize) -> Option<f64> {
    Some(f64::from(long(bytes, at)?.cast_signed()) / 65536.0)
}

fn tag(profile: &[u8], header: usize, name: [u8; 4]) -> Option<&[u8]> {
    const EACH: usize = 12;
    const MOST_TAGS: u32 = 256;

    let count = long(profile, header)?.min(MOST_TAGS) as usize;

    let entry = (0..count)
        .map(|place| header + 4 + place * EACH)
        .find(|at| profile.get(*at..at + 4) == Some(&name))?;
    let at = long(profile, entry + 4)? as usize;
    let length = long(profile, entry + 8)? as usize;

    profile.get(at..at.checked_add(length)?)
}

fn colorant(tag: &[u8]) -> Option<[f64; 3]> {
    (tag.get(..4)? == b"XYZ ").then_some(())?;

    Some([fixed(tag, 8)?, fixed(tag, 12)?, fixed(tag, 16)?])
}

#[cfg(test)]
pub(crate) mod tests {
    use vde_color::Primaries;

    use super::Correction;

    pub(crate) const DISPLAY_P3_UNDER_D50: [[f64; 3]; 3] = [
        [0.515_12, 0.241_2, -0.001_05],
        [0.291_98, 0.692_25, 0.041_89],
        [0.157_1, 0.066_57, 0.784_07],
    ];
    pub(crate) const SRGB_COLORANTS: [[f64; 3]; 3] = [
        [0.436_07, 0.222_49, 0.013_92],
        [0.385_15, 0.716_87, 0.097_10],
        [0.143_07, 0.060_61, 0.714_10],
    ];

    fn fixed(value: f64) -> [u8; 4] {
        ((value * 65536.0).round() as i32).to_be_bytes()
    }

    pub(crate) fn srgb_curve() -> Vec<u8> {
        let numbers = [2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.040_45];

        [&b"para\0\0\0\0\0\x03\0\0"[..], &numbers.map(fixed).concat()].concat()
    }

    pub(crate) fn gamma_curve(gamma: f64) -> Vec<u8> {
        let gamma = ((gamma * 256.0).round() as u16).to_be_bytes();

        [&b"curv\0\0\0\0\0\0\0\x01"[..], &gamma].concat()
    }

    fn table_curve(light: impl Fn(f64) -> f64) -> Vec<u8> {
        let values: Vec<u8> = (0..1024)
            .flat_map(|step| {
                let value = (light(f64::from(step) / 1023.0) * 65535.0).round() as u16;

                value.to_be_bytes()
            })
            .collect();

        [&b"curv\0\0\0\0\0\0\x04\0"[..], &values].concat()
    }

    fn profile_of(space: &[u8; 4], tags: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut header = vec![0; 128];

        header[16..20].copy_from_slice(space);
        header[20..24].copy_from_slice(b"XYZ ");
        header[36..40].copy_from_slice(b"acsp");

        let mut table = (tags.len() as u32).to_be_bytes().to_vec();
        let mut data = Vec::new();
        let data_at = 128 + 4 + tags.len() * 12;

        for (name, value) in tags {
            table.extend(*name);
            table.extend(((data_at + data.len()) as u32).to_be_bytes());
            table.extend((value.len() as u32).to_be_bytes());
            data.extend(value);
        }

        [header, table, data].concat()
    }

    pub(crate) fn matrix_profile(colorants: [[f64; 3]; 3], curve: Vec<u8>) -> Vec<u8> {
        let colorant =
            |values: [f64; 3]| [&b"XYZ \0\0\0\0"[..], &values.map(fixed).concat()].concat();
        let [red, green, blue] = colorants;

        profile_of(
            b"RGB ",
            &[
                (b"rXYZ", colorant(red)),
                (b"gXYZ", colorant(green)),
                (b"bXYZ", colorant(blue)),
                (b"rTRC", curve.clone()),
                (b"gTRC", curve.clone()),
                (b"bTRC", curve),
            ],
        )
    }

    pub(crate) fn grey_profile(curve: Vec<u8>) -> Vec<u8> {
        profile_of(b"GRAY", &[(b"kTRC", curve)])
    }

    #[test]
    fn a_profile_that_says_srgb_in_any_way_costs_nothing() {
        let srgb_light = |signal: f64| {
            if signal <= 0.040_45 {
                signal / 12.92
            } else {
                ((signal + 0.055) / 1.055).powf(2.4)
            }
        };

        for curve in [srgb_curve(), table_curve(srgb_light)] {
            let profile = matrix_profile(SRGB_COLORANTS, curve.clone());

            assert!(Correction::of_a_profile(&profile).is_none());
            assert!(Correction::of_a_profile(&grey_profile(curve)).is_none());
        }

        assert!(Correction::of_code_points(1, 13).is_none());
        assert!(Correction::of_gamma_and_primaries(Some(0.454_55), None).is_none());
        assert!(
            Correction::of_gamma_and_primaries(Some(0.454_55), Some(Primaries::BT709)).is_none()
        );
    }

    #[test]
    fn the_colours_of_a_wider_screen_are_brought_into_srgb() {
        let profile = matrix_profile(DISPLAY_P3_UNDER_D50, srgb_curve());

        let p3 = Correction::of_a_profile(&profile).unwrap();

        assert!(p3.suits(false) && !p3.suits(true));
        assert_eq!(p3.corrected([255, 255, 255]), [255, 255, 255]);
        assert_eq!(p3.corrected([0, 0, 0]), [0, 0, 0]);
        assert_eq!(p3.corrected([128, 128, 128]), [128, 128, 128]);
        assert_eq!(p3.corrected([200, 100, 50]), [215, 93, 31]);
        assert_eq!(p3.corrected([255, 0, 0]), [255, 0, 0]);

        let by_code_points = Correction::of_code_points(12, 13).unwrap();

        assert_eq!(by_code_points.corrected([200, 100, 50]), [215, 93, 31]);
    }

    #[test]
    fn a_grey_profile_and_a_gamma_of_their_own_are_heeded() {
        let grey = Correction::of_a_profile(&grey_profile(gamma_curve(1.0))).unwrap();
        let linear = Correction::of_gamma_and_primaries(Some(1.0), None).unwrap();

        assert!(grey.suits(true) && !grey.suits(false));
        assert!(linear.suits(true) && linear.suits(false));
        assert_eq!(grey.corrected([128; 3]), [188; 3]);
        assert_eq!(linear.corrected([128, 0, 255]), [188, 0, 255]);
    }

    #[test]
    fn a_profile_of_another_kind_cut_off_or_spoilt_is_left_aside_without_a_fault() {
        let whole = matrix_profile(DISPLAY_P3_UNDER_D50, srgb_curve());
        let mut printed = whole.clone();

        printed[16..20].copy_from_slice(b"CMYK");

        assert!(Correction::of_a_profile(&printed).is_none());
        assert!(Correction::of_a_profile(&profile_of(b"RGB ", &[])).is_none());
        assert!(Correction::of_code_points(9, 16).is_none());

        for length in 0..whole.len() {
            assert!(Correction::of_a_profile(&whole[..length]).is_none());
        }

        for place in 0..whole.len() {
            for spoilt in [0x00, 0x7f, 0x80, 0xff] {
                let mut profile = whole.clone();

                profile[place] = spoilt;

                if let Some(correction) = Correction::of_a_profile(&profile) {
                    correction.corrected([13, 130, 255]);
                }
            }
        }

        let table = matrix_profile(DISPLAY_P3_UNDER_D50, table_curve(|signal| signal));

        for place in 128..220 {
            let mut profile = table.clone();

            profile[place..place + 4].copy_from_slice(&[0xff; 4]);
            Correction::of_a_profile(&profile);
        }
    }
}
