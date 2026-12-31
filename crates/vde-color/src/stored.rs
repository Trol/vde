use crate::yuv::{Coefficients, Yuv};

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
    pub yuv: Option<Yuv>,
}

impl Stored {
    pub const AS_USUAL: Self = Self {
        alpha: Alpha::Electrical,
        range: Range::Full,
        yuv: None,
    };

    pub fn usual_for_yuv(lines: i32) -> Self {
        Self {
            range: Range::Limited,
            yuv: Some(Yuv {
                coefficients: Coefficients::usual_for(lines),
                ..Yuv::default()
            }),
            ..Self::AS_USUAL
        }
    }

    pub fn is_as_a_screen_takes_it(&self) -> bool {
        self.range == Range::Full && self.yuv.is_none()
    }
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
    use super::{Range, Stored};
    use crate::{Chroma, Coefficients};

    #[test]
    fn a_screen_takes_neither_a_limited_range_nor_yuv_of_any_range() {
        let limited = Stored {
            range: Range::Limited,
            ..Stored::AS_USUAL
        };
        let yuv = Stored {
            range: Range::Full,
            ..Stored::usual_for_yuv(1080)
        };

        assert!(Stored::AS_USUAL.is_as_a_screen_takes_it());
        assert!(!limited.is_as_a_screen_takes_it());
        assert!(!yuv.is_as_a_screen_takes_it());
    }

    #[test]
    fn yuv_without_a_word_is_limited_with_its_colour_at_the_left() {
        let usual = Stored::usual_for_yuv(576);
        let yuv = usual.yuv.unwrap();

        assert_eq!(usual.range, Range::Limited);
        assert_eq!(yuv.coefficients, Coefficients::Bt601);
        assert_eq!(yuv.chroma, Chroma::Left);
    }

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
