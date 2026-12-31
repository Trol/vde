use std::sync::Arc;

use crate::{
    calibration::Calibration,
    described::Signal,
    display::Display,
    icc::{self, Class, Error, Profile, ReadError, Space},
    primaries::Primaries,
    transfer::{Encoding, Transfer},
};

const USUAL_GAMMA: f64 = 2.2;
const TOLD_GAMMAS: (f64, f64) = (1.0, 10.0);
const BLACKEST_OF_A_WHITE: f64 = 0.1;
const DIMMEST_WHITE: f64 = 0.9;

#[derive(Clone, Debug, PartialEq)]
pub struct Measured {
    pub display: Display,
    pub calibration: Option<Calibration>,
}

impl Measured {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let mut read = |at: u64, into: &mut [u8]| -> Result<(), Error> {
            let start = usize::try_from(at).map_err(|_| Error::TooShort)?;
            let end = start.checked_add(into.len()).ok_or(Error::TooShort)?;

            into.copy_from_slice(bytes.get(start..end).ok_or(Error::TooShort)?);
            Ok(())
        };

        match Self::read_from(bytes.len() as u64, &mut read) {
            Ok(measured) => Ok(measured),
            Err(ReadError::Profile(error) | ReadError::Io(error)) => Err(error),
        }
    }

    pub fn read_from<E>(
        length: u64,
        read_at: impl FnMut(u64, &mut [u8]) -> Result<(), E>,
    ) -> Result<Self, ReadError<E>> {
        let (profile, calibration) = Profile::read_with_calibration(length, read_at)?;
        let display = display_of(&profile).map_err(ReadError::Profile)?;

        Ok(Self {
            display,
            calibration,
        })
    }
}

fn display_of(profile: &Profile) -> Result<Display, Error> {
    if !matches!(profile.version.0, 2 | 4) {
        return Err(Error::UnsupportedVersion(profile.version.0));
    }

    match profile.class {
        Class::Display => {}
        Class::ColourSpace => return Err(Error::UnsupportedClass(*b"spac")),
        Class::Other(class) => return Err(Error::UnsupportedClass(class)),
    }

    let Space::Rgb(rgb) = &profile.space else {
        return Err(Error::UnsupportedSpace);
    };
    let primaries = profile.primaries()?;

    for curve in &rgb.curves {
        if !curve.is_valid()
            || curve.light(0.0) > BLACKEST_OF_A_WHITE
            || curve.light(1.0) < DIMMEST_WHITE
        {
            return Err(Error::InvalidCurve);
        }

        if !curve.rises() {
            return Err(Error::NotMonotone);
        }
    }

    let transfer = icc::quick_transfer(&rgb.curves).unwrap_or_else(|| {
        let (least, most) = TOLD_GAMMAS;

        let told =
            icc::nearest_gamma(&rgb.curves).map_or(USUAL_GAMMA, |gamma| gamma.clamp(least, most));

        Transfer::Table(Arc::new(Encoding::of(
            |channel, signal| rgb.curves[channel].light(signal),
            Signal::Gamma(told),
        )))
    });

    Ok(
        if transfer == Transfer::Srgb && primaries.are_near(&Primaries::BT709) {
            Display::SRGB
        } else {
            Display::sdr(primaries, transfer)
        },
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::Measured;
    use crate::{
        Display, Primaries, Signal, Transfer,
        icc::{
            Error, ReadError,
            tests::{
                DISPLAY_P3_D50, SRGB_D50, build_profile, gamma_curv, para_tag, rgb_profile,
                srgb_para, table_curv, xyz_tag,
            },
        },
    };

    fn profile(colorants: [[f64; 3]; 3], curves: [Vec<u8>; 3]) -> Vec<u8> {
        rgb_profile(4, b"mntr", colorants, curves, true)
    }

    fn all(curve: Vec<u8>) -> [Vec<u8>; 3] {
        [curve.clone(), curve.clone(), curve]
    }

    fn with_tag(mut profile: Vec<u8>, name: &[u8; 4], value: &[u8]) -> Vec<u8> {
        const TABLE_AT: usize = 132;

        let count = u32::from_be_bytes(profile[128..132].try_into().unwrap()) as usize;
        let table_end = TABLE_AT + count * 12;

        for entry in 0..count {
            let at = TABLE_AT + entry * 12 + 4;
            let offset = u32::from_be_bytes(profile[at..at + 4].try_into().unwrap()) + 12;

            profile[at..at + 4].copy_from_slice(&offset.to_be_bytes());
        }

        let offset = (profile.len() + 12) as u32;
        let entry = [
            *name,
            offset.to_be_bytes(),
            (value.len() as u32).to_be_bytes(),
        ]
        .concat();

        profile.splice(table_end..table_end, entry);
        profile[128..132].copy_from_slice(&(count as u32 + 1).to_be_bytes());
        profile.extend(value);

        let length = profile.len() as u32;

        profile[..4].copy_from_slice(&length.to_be_bytes());
        profile
    }

    fn halving_blue() -> Vec<u8> {
        let numbers: Vec<u8> = [[1.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 0.0, 0.5]]
            .into_iter()
            .flatten()
            .flat_map(|number: f64| ((number * 65_536.0).round() as i32).to_be_bytes())
            .collect();

        [&b"vcgt\0\0\0\0\0\0\0\x01"[..], &numbers].concat()
    }

    #[test]
    fn curves_that_are_srgb_or_one_gamma_take_the_quick_way() {
        let srgb = Measured::from_bytes(&profile(SRGB_D50, all(srgb_para()))).unwrap();

        assert_eq!(srgb.display, Display::SRGB);
        assert_eq!(srgb.calibration, None);

        let sampled = table_curv(1024, |signal| Transfer::Srgb.decoded(signal));
        let sampled = Measured::from_bytes(&profile(SRGB_D50, all(sampled))).unwrap();

        assert_eq!(sampled.display, Display::SRGB);

        let steeper = Measured::from_bytes(&profile(SRGB_D50, all(gamma_curv(2.4)))).unwrap();

        assert!(
            matches!(steeper.display.transfer, Transfer::Gamma(gamma) if (gamma - 2.4).abs() < 2e-3)
        );

        let nearly = [2.2, 2.203, 2.197].map(|gamma| table_curv(1024, |signal| signal.powf(gamma)));
        let nearly = Measured::from_bytes(&profile(SRGB_D50, nearly)).unwrap();

        assert!(
            matches!(nearly.display.transfer, Transfer::Gamma(gamma) if (gamma - 2.2).abs() < 2e-3)
        );
    }

    #[test]
    fn a_profile_tells_its_corners_and_its_white_is_the_panels() {
        let measured = Measured::from_bytes(&profile(DISPLAY_P3_D50, all(srgb_para()))).unwrap();
        let primaries = measured.display.primaries;

        assert!(primaries.are_near(&Primaries::DISPLAY_P3), "{primaries:?}");
        assert_eq!(measured.display.panel, primaries);
        assert_eq!(measured.display.white, None);
        assert_eq!(measured.display.described().primaries, primaries);
        assert_eq!(measured.display.described().signal, Signal::Srgb);
    }

    #[test]
    fn curves_that_differ_are_met_by_a_table_within_half_a_step_of_ten_bits() {
        const GAMMAS: [f64; 3] = [1.8, 2.2, 2.6];

        let curves = GAMMAS.map(|gamma| para_tag(0, &[gamma]));
        let measured = Measured::from_bytes(&profile(SRGB_D50, curves)).unwrap();
        let Transfer::Table(ref encoding) = measured.display.transfer else {
            panic!("{:?}", measured.display.transfer);
        };

        for (channel, gamma) in GAMMAS.into_iter().enumerate() {
            for step in 0..=4000 {
                let light = (f64::from(step) / 4000.0).powf(2.4);
                let found = measured.display.transfer.encoded_in(channel, light);
                let exact = light.powf(1.0 / gamma);

                assert!(
                    (found - exact).abs() < 0.5 / 1023.0,
                    "{channel} {light}: {found} {exact}"
                );
            }
        }

        assert!(
            matches!(encoding.said(), Signal::Gamma(told) if (told - 2.2).abs() < 0.01),
            "{:?}",
            encoding.said()
        );
        assert_eq!(measured.display.described().signal, encoding.said());
        assert_eq!(measured.display, measured.clone().display);
        assert!(matches!(
            measured.display.transfer,
            Transfer::Table(ref held) if Arc::ptr_eq(held, encoding)
        ));
    }

    #[test]
    fn a_profile_no_screen_can_go_by_says_why() {
        let dipping = table_curv(64, |signal| {
            if (0.4..0.5).contains(&signal) {
                0.05
            } else {
                signal
            }
        });
        let dim = table_curv(64, |signal| signal * 0.5);
        let grey = table_curv(64, |signal| 0.3 + 0.7 * signal);
        let lookup_only = build_profile(
            4,
            b"mntr",
            b"RGB ",
            b"XYZ ",
            &[
                (b"wtpt", xyz_tag([0.95, 1.0, 1.09])),
                (b"A2B0", vec![0; 64]),
            ],
        );

        let cases = [
            (
                rgb_profile(4, b"spac", SRGB_D50, all(srgb_para()), true),
                Error::UnsupportedClass(*b"spac"),
            ),
            (
                rgb_profile(5, b"mntr", SRGB_D50, all(srgb_para()), true),
                Error::UnsupportedVersion(5),
            ),
            (lookup_only, Error::MissingTag(*b"rXYZ")),
            (profile(SRGB_D50, all(dipping)), Error::NotMonotone),
            (profile(SRGB_D50, all(dim)), Error::InvalidCurve),
            (profile(SRGB_D50, all(grey)), Error::InvalidCurve),
            (b"not a profile".to_vec(), Error::TooShort),
        ];

        for (bytes, why) in cases {
            assert_eq!(Measured::from_bytes(&bytes), Err(why));
        }
    }

    #[test]
    fn a_calibration_of_the_card_is_read_beside_the_curves_and_a_hostile_one_refused() {
        let plain = profile(SRGB_D50, all(srgb_para()));

        let calibrated =
            Measured::from_bytes(&with_tag(plain.clone(), b"vcgt", &halving_blue())).unwrap();
        let calibration = calibrated.calibration.unwrap();

        assert_eq!(calibrated.display, Display::SRGB);
        assert!((calibration.applied(2, 1.0) - 0.5).abs() < 1e-3);
        assert!((calibration.applied(0, 1.0) - 1.0).abs() < 1e-3);

        let cut = &halving_blue()[..30];
        let inside_out = [&b"vcgt\0\0\0\0\0\0\0\x09"[..], &[0; 36]].concat();

        for hostile in [cut, &inside_out] {
            assert_eq!(
                Measured::from_bytes(&with_tag(plain.clone(), b"vcgt", hostile)),
                Err(Error::BadTag(*b"vcgt"))
            );
        }

        let mut outside = with_tag(plain, b"vcgt", &halving_blue());

        let length = outside.len() - 1;

        outside.truncate(length);

        assert_eq!(
            Measured::from_bytes(&outside),
            Err(Error::TagOutOfBounds(*b"vcgt"))
        );
    }

    #[test]
    fn a_read_that_fails_is_told_apart_from_a_bad_profile() {
        let found = Measured::read_from(1000, |_, _| Err("gone"));

        assert_eq!(found, Err(ReadError::Io("gone")));
    }
}
