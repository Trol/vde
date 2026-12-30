#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Alpha {
    #[default]
    Electrical,
    Optical,
    Straight,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Range {
    #[default]
    Full,
    Limited,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stored {
    pub alpha: Alpha,
    pub range: Range,
}

impl Stored {
    pub const AS_USUAL: Self = Self {
        alpha: Alpha::Electrical,
        range: Range::Full,
    };
}

impl Range {
    pub fn black_and_stretch(self, bits: u32) -> (f64, f64) {
        match self {
            Self::Full => (0.0, 1.0),

            Self::Limited => {
                let steps = f64::from(1_u32 << bits.saturating_sub(8));
                let most = f64::from((1_u32 << bits) - 1);

                (16.0 * steps / most, most / (219.0 * steps))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Range;

    #[test]
    fn a_limited_range_goes_from_sixteen_to_two_hundred_and_thirty_five_in_eight_bits() {
        for (bits, black, white) in [(8, 16.0, 235.0), (10, 64.0, 940.0)] {
            let most = f64::from((1_u32 << bits) - 1);
            let (found, stretch) = Range::Limited.black_and_stretch(bits);

            assert!((found - black / most).abs() < 1e-12, "{bits}");
            assert!(
                ((white / most - found) * stretch - 1.0).abs() < 1e-12,
                "{bits}"
            );
        }

        assert_eq!(Range::Full.black_and_stretch(10), (0.0, 1.0));
    }
}
