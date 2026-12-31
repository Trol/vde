use std::array;

use vde_color::{Chromaticity, Colours, Parametric, Primaries, Signal, TABLE_POINTS};

pub(super) const MOST_BYTES_OF_COLOURS: u64 = 1 + 8 * 8 + 3 * 2 * TABLE_POINTS as u64;

const SRGB: u8 = 0;
const LINEAR: u8 = 1;
const GAMMA: u8 = 2;
const PARAMETRIC: u8 = 3;
const TABLE: u8 = 4;
const PQ: u8 = 5;
const HLG: u8 = 6;

pub(super) fn written(colours: &Colours) -> Vec<u8> {
    let Primaries {
        red,
        green,
        blue,
        white,
    } = colours.primaries;

    let mut written = vec![kind_of(colours.signal)];

    for corner in [red, green, blue, white] {
        written.extend(corner.x.to_ne_bytes());
        written.extend(corner.y.to_ne_bytes());
    }

    match colours.signal {
        Signal::Srgb | Signal::Linear | Signal::Pq | Signal::Hlg => {}
        Signal::Gamma(gamma) => written.extend(gamma.to_ne_bytes()),

        Signal::Parametric(curves) => {
            for number in curves.iter().flat_map(numbers_of) {
                written.extend(number.to_ne_bytes());
            }
        }

        Signal::Table(tables) => {
            for point in tables.iter().flatten() {
                written.extend(point.to_ne_bytes());
            }
        }
    }

    written
}

pub(super) fn read_back(written: &[u8]) -> Option<Colours> {
    let (&kind, mut rest) = written.split_first()?;

    let mut corner = || {
        Some(Chromaticity {
            x: f64::from_ne_bytes(taken(&mut rest)?),
            y: f64::from_ne_bytes(taken(&mut rest)?),
        })
    };

    let primaries = Primaries {
        red: corner()?,
        green: corner()?,
        blue: corner()?,
        white: corner()?,
    };

    let signal = match kind {
        SRGB => Signal::Srgb,
        LINEAR => Signal::Linear,
        GAMMA => Signal::Gamma(f64::from_ne_bytes(taken(&mut rest)?)),
        PQ => Signal::Pq,
        HLG => Signal::Hlg,

        PARAMETRIC => Signal::Parametric([
            parametric(&mut rest)?,
            parametric(&mut rest)?,
            parametric(&mut rest)?,
        ]),

        TABLE => Signal::Table([table(&mut rest)?, table(&mut rest)?, table(&mut rest)?]),
        _ => return None,
    };

    rest.is_empty().then_some(Colours { primaries, signal })
}

const fn kind_of(signal: Signal) -> u8 {
    match signal {
        Signal::Srgb => SRGB,
        Signal::Linear => LINEAR,
        Signal::Gamma(_) => GAMMA,
        Signal::Parametric(_) => PARAMETRIC,
        Signal::Table(_) => TABLE,
        Signal::Pq => PQ,
        Signal::Hlg => HLG,
    }
}

fn numbers_of(curve: &Parametric) -> [f32; 7] {
    let Parametric {
        gamma,
        scale,
        offset,
        slope,
        from,
        above,
        below,
    } = *curve;

    [gamma, scale, offset, slope, from, above, below]
}

fn parametric(rest: &mut &[u8]) -> Option<Parametric> {
    let mut numbers = [0.0; 7];

    for number in &mut numbers {
        *number = f32::from_ne_bytes(taken(rest)?);
    }

    let [gamma, scale, offset, slope, from, above, below] = numbers;

    Some(Parametric {
        gamma,
        scale,
        offset,
        slope,
        from,
        above,
        below,
    })
}

fn table(rest: &mut &[u8]) -> Option<[u16; TABLE_POINTS]> {
    let bytes: [u8; 2 * TABLE_POINTS] = taken(rest)?;

    Some(array::from_fn(|at| {
        u16::from_ne_bytes([bytes[2 * at], bytes[2 * at + 1]])
    }))
}

fn taken<const N: usize>(rest: &mut &[u8]) -> Option<[u8; N]> {
    let (taken, after) = rest.split_first_chunk()?;

    *rest = after;
    Some(*taken)
}

#[cfg(test)]
mod tests {
    use vde_color::{Colours, Parametric, Primaries, Signal, TABLE_POINTS};

    use super::{MOST_BYTES_OF_COLOURS, read_back, written};

    #[test]
    fn colours_are_read_back_as_they_were_written_and_nothing_cut_or_longer_is() {
        let curve = Parametric {
            gamma: 2.4,
            scale: 0.9,
            offset: 0.1,
            slope: 0.08,
            from: 0.04,
            above: 0.0,
            below: 0.0,
        };

        for signal in [
            Signal::Srgb,
            Signal::Linear,
            Signal::Gamma(1.8),
            Signal::Parametric([curve; 3]),
            Signal::Table([[7; TABLE_POINTS]; 3]),
            Signal::Pq,
            Signal::Hlg,
        ] {
            let colours = Colours {
                primaries: Primaries::DISPLAY_P3,
                signal,
            };

            let mut told = written(&colours);

            assert!(told.len() as u64 <= MOST_BYTES_OF_COLOURS);
            assert_eq!(read_back(&told), Some(colours));
            assert_eq!(read_back(&told[..told.len() - 1]), None);

            told.push(0);

            assert_eq!(read_back(&told), None);
        }

        assert_eq!(read_back(&[]), None);
        assert_eq!(read_back(&[0xff; 65]), None);
    }
}
