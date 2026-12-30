use std::cmp::Ordering;

use crate::natural::Natural;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ratio {
    is_negative: bool,
    top: Natural,
    bottom: Natural,
}

impl Ord for Ratio {
    fn cmp(&self, other: &Self) -> Ordering {
        let sides = self
            .top
            .times(&other.bottom)
            .cmp(&other.top.times(&self.bottom));

        match (self.is_negative, other.is_negative) {
            (false, false) => sides,
            (true, true) => sides.reverse(),
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
        }
    }
}

impl PartialOrd for Ratio {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ratio {
    pub fn new(is_negative: bool, top: Natural, bottom: Natural) -> Self {
        let is_negative = is_negative && !top.is_zero();

        if bottom.is_one() {
            return Self::already_reduced(is_negative, top, bottom);
        }

        let shared = top.common_divisor(&bottom);

        Self {
            is_negative,
            top: top.divided(&shared).0,
            bottom: bottom.divided(&shared).0,
        }
    }

    pub fn already_reduced(is_negative: bool, top: Natural, bottom: Natural) -> Self {
        Self {
            is_negative: is_negative && !top.is_zero(),
            top,
            bottom,
        }
    }

    pub fn natural(number: Natural) -> Self {
        Self::already_reduced(false, number, Natural::from(1))
    }

    pub fn whole(number: u128) -> Self {
        Self::natural(Natural::from(number))
    }

    pub fn fraction(top: u128, bottom: u128) -> Self {
        Self::new(false, Natural::from(top), Natural::from(bottom))
    }

    pub fn from_integral(number: f64) -> Self {
        const MANTISSA_BITS: u64 = 52;
        const EXPONENT_BIAS: i64 = 1023 + MANTISSA_BITS as i64;

        let bits = number.to_bits();
        let exponent = ((bits >> MANTISSA_BITS) & 0x7ff) as i64 - EXPONENT_BIAS;
        let mantissa = bits & ((1 << MANTISSA_BITS) - 1) | 1 << MANTISSA_BITS;

        let magnitude = Natural::from(u128::from(mantissa));
        let magnitude = match u64::try_from(exponent) {
            Ok(up) => magnitude.shifted_up(up),
            Err(_) => magnitude.shifted_down(exponent.unsigned_abs()),
        };

        Self::new(number < 0.0, magnitude, Natural::from(1))
    }

    pub fn top(&self) -> &Natural {
        &self.top
    }

    pub fn bottom(&self) -> &Natural {
        &self.bottom
    }

    pub fn is_zero(&self) -> bool {
        self.top.is_zero()
    }

    pub fn is_negative(&self) -> bool {
        self.is_negative
    }

    pub fn is_whole(&self) -> bool {
        self.bottom.is_one()
    }

    pub fn bits(&self) -> u64 {
        self.top.bits().max(self.bottom.bits())
    }

    pub fn to_i64(&self) -> Option<i64> {
        let magnitude = i128::try_from(self.top.to_u128()?).ok()?;
        let signed = if self.is_negative {
            -magnitude
        } else {
            magnitude
        };

        self.is_whole().then(|| i64::try_from(signed).ok())?
    }

    pub fn to_f64(&self) -> f64 {
        const KEPT_BITS: i64 = 65;
        const FARTHEST: i64 = 4000;

        if self.is_zero() {
            return 0.0;
        }

        let shift = KEPT_BITS - (self.top.bits() as i64 - self.bottom.bits() as i64);
        let (quotient, _) = match u64::try_from(shift) {
            Ok(up) => self.top.shifted_up(up).divided(&self.bottom),
            Err(_) => self
                .top
                .divided(&self.bottom.shifted_up(shift.unsigned_abs())),
        };

        let scale = (-shift).clamp(-FARTHEST, FARTHEST) as i32;
        let magnitude = quotient.to_u128().unwrap_or(u128::MAX) as f64
            * 2_f64.powi(scale / 2)
            * 2_f64.powi(scale - scale / 2);

        if self.is_negative {
            -magnitude
        } else {
            magnitude
        }
    }

    pub fn negated(&self) -> Self {
        Self {
            is_negative: !self.is_negative && !self.is_zero(),
            top: self.top.clone(),
            bottom: self.bottom.clone(),
        }
    }

    pub fn magnitude(&self) -> Self {
        Self {
            is_negative: false,
            top: self.top.clone(),
            bottom: self.bottom.clone(),
        }
    }

    pub fn plus(&self, other: &Self) -> Self {
        let ours = self.top.times(&other.bottom);
        let theirs = other.top.times(&self.bottom);
        let bottom = self.bottom.times(&other.bottom);

        if self.is_negative == other.is_negative {
            Self::new(self.is_negative, ours.plus(&theirs), bottom)
        } else if ours >= theirs {
            Self::new(self.is_negative, ours.minus(&theirs), bottom)
        } else {
            Self::new(other.is_negative, theirs.minus(&ours), bottom)
        }
    }

    pub fn minus(&self, other: &Self) -> Self {
        self.plus(&other.negated())
    }

    pub fn times(&self, other: &Self) -> Self {
        Self::new(
            self.is_negative != other.is_negative,
            self.top.times(&other.top),
            self.bottom.times(&other.bottom),
        )
    }

    pub fn divided(&self, other: &Self) -> Option<Self> {
        (!other.is_zero()).then(|| {
            Self::new(
                self.is_negative != other.is_negative,
                self.top.times(&other.bottom),
                self.bottom.times(&other.top),
            )
        })
    }

    pub fn floored(&self) -> Self {
        let (quotient, rest) = self.top.divided(&self.bottom);

        let quotient = if self.is_negative && !rest.is_zero() {
            quotient.plus(&Natural::from(1))
        } else {
            quotient
        };

        Self::new(self.is_negative, quotient, Natural::from(1))
    }

    pub fn ceiled(&self) -> Self {
        self.negated().floored().negated()
    }

    pub fn rounded(&self) -> Self {
        let half_up = self.magnitude().plus(&Self::fraction(1, 2)).floored();

        if self.is_negative {
            half_up.negated()
        } else {
            half_up
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Ratio;

    #[test]
    fn a_ratio_is_as_near_a_float_as_a_float_can_be() {
        assert_eq!(Ratio::fraction(1, 3).to_f64(), 1.0 / 3.0);
        assert_eq!(Ratio::fraction(5, 2).negated().to_f64(), -2.5);
        assert_eq!(Ratio::whole(1 << 90).to_f64(), 2_f64.powi(90));
        assert_eq!(Ratio::from_integral(-1e300).to_f64(), -1e300);
        assert_eq!(Ratio::from_integral(12.0), Ratio::whole(12));
    }

    #[test]
    fn halves_are_rounded_away_from_nothing() {
        let half = Ratio::fraction(5, 2);

        assert_eq!(half.rounded(), Ratio::whole(3));
        assert_eq!(half.negated().rounded(), Ratio::whole(3).negated());
        assert_eq!(half.negated().floored(), Ratio::whole(3).negated());
        assert_eq!(half.negated().ceiled(), Ratio::whole(2).negated());
    }
}
