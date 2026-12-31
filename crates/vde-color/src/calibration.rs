use std::array;

use crate::transfer::between;

pub(crate) const MOST_TAG_BYTES: usize = TABLE_AT + 3 * u16::MAX as usize * 2;
const KIND_AT: usize = 8;
const FORMULA_AT: usize = 12;
const TABLE_AT: usize = 18;
const FORMULA_POINTS: usize = 1024;
const MOST_OF_A_BLACK: f64 = 0.5;
const LEAST_OF_A_MIDDLE: f64 = 0.125;
const LEAST_OF_A_WHITE: f64 = 0.5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Calibration {
    channels: [Vec<u16>; 3],
}

impl Calibration {
    pub(crate) fn parsed(tag: &[u8]) -> Option<Self> {
        (tag.get(..4)? == b"vcgt").then_some(())?;

        let channels = match u32::from_be_bytes(tag.get(KIND_AT..FORMULA_AT)?.try_into().ok()?) {
            0 => tables_of(tag)?,
            1 => formulas_of(tag)?,
            _ => return None,
        };

        channels
            .iter()
            .all(|channel| {
                channel.is_sorted()
                    && between(channel, 0.0) <= MOST_OF_A_BLACK
                    && between(channel, 0.5) >= LEAST_OF_A_MIDDLE
                    && between(channel, 1.0) >= LEAST_OF_A_WHITE
            })
            .then_some(Self { channels })
    }

    pub fn applied(&self, channel: usize, signal: f64) -> f64 {
        between(&self.channels[channel], signal)
    }

    pub fn laid_over(&self, table: &mut [[u16; 3]]) {
        for entry in table {
            *entry = array::from_fn(|channel| {
                let signal = f64::from(entry[channel]) / f64::from(u16::MAX);

                (self.applied(channel, signal) * f64::from(u16::MAX)).round() as u16
            });
        }
    }
}

fn tables_of(tag: &[u8]) -> Option<[Vec<u16>; 3]> {
    let short = |at: usize| {
        Some(usize::from(u16::from_be_bytes(
            tag.get(at..at + 2)?.try_into().ok()?,
        )))
    };
    let [held, count, bytes] = [short(FORMULA_AT)?, short(14)?, short(16)?];

    if !matches!(held, 1 | 3) || count < 2 || !matches!(bytes, 1 | 2) {
        return None;
    }

    let values = tag.get(TABLE_AT..TABLE_AT + held * count * bytes)?;
    let channel = |channel: usize| -> Vec<u16> {
        let start = channel.min(held - 1) * count * bytes;

        values[start..start + count * bytes]
            .chunks_exact(bytes)
            .map(|value| match *value {
                [high, low] => u16::from_be_bytes([high, low]),
                _ => u16::from(value[0]) * 257,
            })
            .collect()
    };

    Some(array::from_fn(channel))
}

fn formulas_of(tag: &[u8]) -> Option<[Vec<u16>; 3]> {
    let number = |place: usize| {
        let at = FORMULA_AT + place * 4;
        let bytes = tag.get(at..at + 4)?.try_into().ok()?;

        Some(f64::from(i32::from_be_bytes(bytes)) / 65_536.0)
    };
    let mut channels: [Vec<u16>; 3] = Default::default();

    for (channel, points) in channels.iter_mut().enumerate() {
        let [gamma, least, most] = [
            number(channel * 3)?,
            number(channel * 3 + 1)?,
            number(channel * 3 + 2)?,
        ];

        if gamma <= 0.0 || least < 0.0 || most > 1.0 || least > most {
            return None;
        }

        *points = (0..FORMULA_POINTS)
            .map(|point| {
                let signal = point as f64 / (FORMULA_POINTS - 1) as f64;
                let value = least + (most - least) * signal.powf(gamma);

                (value * f64::from(u16::MAX)).round() as u16
            })
            .collect();
    }

    Some(channels)
}

#[cfg(test)]
mod tests {
    use super::Calibration;

    fn tag(kind: u32, rest: &[u8]) -> Vec<u8> {
        [&b"vcgt\0\0\0\0"[..], &kind.to_be_bytes(), rest].concat()
    }

    fn table_tag(channels: u16, count: u16, bytes: u16, values: &[u8]) -> Vec<u8> {
        let head = [channels, count, bytes].map(u16::to_be_bytes).concat();

        tag(0, &[&head, values].concat())
    }

    fn formula_tag(channels: [[f64; 3]; 3]) -> Vec<u8> {
        let numbers: Vec<u8> = channels
            .into_iter()
            .flatten()
            .flat_map(|number| ((number * 65_536.0).round() as i32).to_be_bytes())
            .collect();

        tag(1, &numbers)
    }

    fn assert_near(found: f64, wanted: f64) {
        assert!((found - wanted).abs() < 3e-3, "{found} is not {wanted}");
    }

    #[test]
    fn a_table_of_eight_or_sixteen_bits_and_of_one_channel_or_three_is_read() {
        let eight =
            Calibration::parsed(&table_tag(3, 3, 1, &[0, 64, 255, 0, 128, 255, 0, 192, 255]))
                .unwrap();

        assert_near(eight.applied(0, 0.5), 64.0 / 255.0);
        assert_near(eight.applied(1, 0.5), 128.0 / 255.0);
        assert_near(eight.applied(2, 0.5), 192.0 / 255.0);
        assert_near(eight.applied(2, 0.75), (192.0 + 255.0) / 2.0 / 255.0);

        let sixteen: Vec<u8> = [0_u16, 20_000, 60_000]
            .into_iter()
            .flat_map(u16::to_be_bytes)
            .collect();
        let grey = Calibration::parsed(&table_tag(1, 3, 2, &sixteen)).unwrap();

        for channel in 0..3 {
            assert_near(grey.applied(channel, 0.5), 20_000.0 / 65_535.0);
            assert_near(grey.applied(channel, 1.0), 60_000.0 / 65_535.0);
        }
    }

    #[test]
    fn a_formula_gives_each_channel_its_gamma_between_its_ends() {
        let formula = Calibration::parsed(&formula_tag([
            [1.0, 0.0, 1.0],
            [2.0, 0.1, 0.9],
            [0.5, 0.0, 0.8],
        ]))
        .unwrap();

        assert_near(formula.applied(0, 0.3), 0.3);
        assert_near(formula.applied(1, 0.0), 0.1);
        assert_near(formula.applied(1, 0.5), 0.1 + 0.8 * 0.25);
        assert_near(formula.applied(2, 0.25), 0.8 * 0.5);
    }

    #[test]
    fn hostile_tags_are_refused() {
        let whole = table_tag(3, 2, 1, &[0, 255, 0, 255, 0, 255]);
        let mut huge = table_tag(3, u16::MAX, 2, &[0; 12]);

        huge.truncate(30);

        let refused = [
            Vec::new(),
            b"curv\0\0\0\0\0\0\0\0".to_vec(),
            tag(2, &[0; 36]),
            whole[..whole.len() - 1].to_vec(),
            whole[..13].to_vec(),
            huge,
            table_tag(2, 2, 1, &[0, 255, 0, 255]),
            table_tag(3, 1, 1, &[255; 3]),
            table_tag(3, 0, 1, &[]),
            table_tag(3, 2, 3, &[255; 18]),
            table_tag(1, 2, 1, &[0, 0]),
            table_tag(1, 2, 1, &[255, 0]),
            table_tag(1, 3, 1, &[0, 200, 190]),
            table_tag(1, 2, 1, &[200, 255]),
            table_tag(1, 4, 1, &[0, 0, 0, 255]),
            formula_tag([[0.0, 0.0, 1.0]; 3]),
            formula_tag([[-1.0, 0.0, 1.0]; 3]),
            formula_tag([[1.0, -0.1, 1.0]; 3]),
            formula_tag([[1.0, 0.0, 1.5]; 3]),
            formula_tag([[1.0, 0.9, 0.8]; 3]),
            formula_tag([[1.0, 0.0, 0.1]; 3]),
            formula_tag([[1.0, 0.0, 1.0]; 3])[..40].to_vec(),
        ];

        assert!(Calibration::parsed(&whole).is_some());

        for (place, tag) in refused.into_iter().enumerate() {
            assert_eq!(Calibration::parsed(&tag), None, "{place}");
        }
    }

    #[test]
    fn it_is_laid_over_what_a_table_says() {
        let halved = Calibration::parsed(&formula_tag([
            [1.0, 0.0, 1.0],
            [1.0, 0.0, 0.5],
            [2.0, 0.0, 1.0],
        ]))
        .unwrap();
        let mut table = [[0; 3], [32_768; 3], [u16::MAX; 3]];

        halved.laid_over(&mut table);

        assert_eq!(table[0], [0; 3]);

        assert_near(f64::from(table[1][0]) / 65_535.0, 0.5);
        assert_near(f64::from(table[1][1]) / 65_535.0, 0.25);
        assert_near(f64::from(table[1][2]) / 65_535.0, 0.25);
        assert_near(f64::from(table[2][1]) / 65_535.0, 0.5);
    }
}
