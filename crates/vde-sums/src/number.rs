use std::{cmp::Ordering, ops::Range};

use crate::{natural::Natural, ratio::Ratio, trouble::Trouble};

pub(crate) const MOST_BITS: u64 = 16_384;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Number {
    Exact(Ratio),
    Near(f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Snag {
    DividedByZero,
    OutOfRange,
    Undefined,
    NotWhole,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Bitwise {
    And,
    Or,
    Xor,
}

pub(crate) type Reckoned = std::result::Result<Number, Snag>;

impl Snag {
    pub fn at(self, at: Range<usize>) -> Trouble {
        match self {
            Self::DividedByZero => Trouble::DividedByZero { at },
            Self::OutOfRange => Trouble::OutOfRange { at },
            Self::Undefined => Trouble::Undefined { at },
            Self::NotWhole => Trouble::NotWhole { at },
        }
    }
}

impl Number {
    pub fn whole(number: u128) -> Self {
        Self::Exact(Ratio::whole(number))
    }

    pub fn fraction(top: u128, bottom: u128) -> Self {
        Self::Exact(Ratio::fraction(top, bottom))
    }

    pub fn near(number: f64) -> Reckoned {
        if number.is_nan() {
            Err(Snag::Undefined)
        } else if number.is_infinite() {
            Err(Snag::OutOfRange)
        } else {
            Ok(Self::Near(number))
        }
    }

    pub fn fitting(ratio: Ratio) -> Reckoned {
        if ratio.bits() > MOST_BITS {
            Self::near(ratio.to_f64())
        } else {
            Ok(Self::Exact(ratio))
        }
    }

    pub fn to_f64(&self) -> f64 {
        match self {
            Self::Exact(ratio) => ratio.to_f64(),
            Self::Near(number) => *number,
        }
    }

    pub fn is_zero(&self) -> bool {
        match self {
            Self::Exact(ratio) => ratio.is_zero(),
            Self::Near(number) => *number == 0.0,
        }
    }

    pub fn is_negative(&self) -> bool {
        match self {
            Self::Exact(ratio) => ratio.is_negative(),
            Self::Near(number) => *number < 0.0,
        }
    }

    pub fn exact_whole(&self) -> std::result::Result<&Ratio, Snag> {
        match self {
            Self::Exact(ratio) if ratio.is_whole() => Ok(ratio),
            _ => Err(Snag::NotWhole),
        }
    }

    pub fn limbs(&self) -> u64 {
        match self {
            Self::Exact(ratio) => (ratio.top().limbs().len() + ratio.bottom().limbs().len()) as u64,
            Self::Near(_) => 1,
        }
    }

    pub fn is_fraction(&self) -> bool {
        matches!(self, Self::Exact(ratio) if !ratio.is_whole())
    }

    pub fn compare(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Exact(left), Self::Exact(right)) => left.cmp(right),
            _ => self.to_f64().total_cmp(&other.to_f64()),
        }
    }

    pub fn plus(&self, other: &Self) -> Reckoned {
        const LOST_IN_ROUNDING: f64 = 1e-15;

        match (self, other) {
            (Self::Exact(left), Self::Exact(right)) => Self::fitting(left.plus(right)),

            _ => {
                let (left, right) = (self.to_f64(), other.to_f64());

                let sum = left + right;

                if sum.abs() < left.abs().max(right.abs()) * LOST_IN_ROUNDING {
                    Ok(Self::Near(0.0))
                } else {
                    Self::near(sum)
                }
            }
        }
    }

    pub fn minus(&self, other: &Self) -> Reckoned {
        self.plus(&other.negated())
    }

    pub fn times(&self, other: &Self) -> Reckoned {
        match (self, other) {
            (Self::Exact(left), Self::Exact(right)) => Self::fitting(left.times(right)),
            _ => Self::near(self.to_f64() * other.to_f64()),
        }
    }

    pub fn divided(&self, other: &Self) -> Reckoned {
        if other.is_zero() {
            return Err(Snag::DividedByZero);
        }

        match (self, other) {
            (Self::Exact(left), Self::Exact(right)) => left
                .divided(right)
                .ok_or(Snag::DividedByZero)
                .and_then(Self::fitting),
            _ => Self::near(self.to_f64() / other.to_f64()),
        }
    }

    pub fn remainder(&self, divisor: &Self) -> Reckoned {
        let quotient = self.divided(divisor)?.floored()?;

        self.minus(&divisor.times(&quotient)?)
    }

    pub fn negated(&self) -> Self {
        match self {
            Self::Exact(ratio) => Self::Exact(ratio.negated()),
            Self::Near(number) => Self::Near(-number),
        }
    }

    pub fn magnitude(&self) -> Self {
        match self {
            Self::Exact(ratio) => Self::Exact(ratio.magnitude()),
            Self::Near(number) => Self::Near(number.abs()),
        }
    }

    pub fn floored(&self) -> Reckoned {
        self.made_whole(Ratio::floored, f64::floor)
    }

    pub fn ceiled(&self) -> Reckoned {
        self.made_whole(Ratio::ceiled, f64::ceil)
    }

    pub fn rounded(&self) -> Reckoned {
        self.made_whole(Ratio::rounded, f64::round)
    }

    pub fn raised(&self, exponent: &Self) -> Reckoned {
        if self.is_zero() && exponent.is_negative() {
            return Err(Snag::DividedByZero);
        }

        if let (Self::Exact(base), Self::Exact(exponent)) = (self, exponent)
            && let Some(exact) = exact_power(base, exponent)
        {
            return Ok(Self::Exact(exact));
        }

        let (base, power) = (self.to_f64(), exponent.to_f64());

        let odd_root = match exponent {
            Self::Exact(ratio) if base < 0.0 && !ratio.is_whole() => {
                ratio.bottom().is_odd().then(|| ratio.top().is_odd())
            }

            _ => None,
        };
        let result = match odd_root {
            Some(true) => -(-base).powf(power),
            Some(false) => (-base).powf(power),
            None => base.powf(power),
        };

        if result == 0.0 && base != 0.0 {
            Err(Snag::OutOfRange)
        } else {
            Self::near(result)
        }
    }

    pub fn rooted(&self, degree: &Self) -> Reckoned {
        let degree = degree.exact_whole()?;

        if degree.is_negative() || degree.is_zero() {
            return Err(Snag::Undefined);
        }

        let is_odd = degree.top().is_odd();

        if self.is_negative() && !is_odd {
            return Err(Snag::Undefined);
        }

        if let Self::Exact(ratio) = self
            && let Some(root) = degree
                .to_i64()
                .and_then(|degree| u32::try_from(degree).ok())
                .and_then(|degree| exact_root(ratio, degree))
        {
            return Ok(Self::Exact(root));
        }

        let magnitude = self.to_f64().abs();
        let root = match degree.to_i64() {
            Some(2) => magnitude.sqrt(),
            Some(3) => magnitude.cbrt(),
            _ => magnitude.powf(1.0 / degree.to_f64()),
        };

        Self::near(if self.is_negative() { -root } else { root })
    }

    pub fn factorial(&self) -> Reckoned {
        let number = self.exact_whole()?;

        if number.is_negative() {
            return Err(Snag::Undefined);
        }

        let last = number.to_i64().ok_or(Snag::OutOfRange)?;
        let mut product = Natural::from(1);

        for factor in 2..=last {
            product = product.times(&Natural::from(factor as u128));

            if product.bits() > MOST_BITS {
                return Err(Snag::OutOfRange);
            }
        }

        Ok(Self::Exact(Ratio::natural(product)))
    }

    pub fn common_divisor(&self, other: &Self) -> Reckoned {
        let (left, right) = (self.exact_whole()?, other.exact_whole()?);

        Ok(Self::Exact(Ratio::natural(
            left.top().common_divisor(right.top()),
        )))
    }

    pub fn common_multiple(&self, other: &Self) -> Reckoned {
        let shared = self.common_divisor(other)?;

        if shared.is_zero() {
            return Ok(Self::whole(0));
        }

        Ok(self.divided(&shared)?.times(other)?.magnitude())
    }

    pub fn bitwise(&self, operation: Bitwise, other: &Self) -> Reckoned {
        let (left, right) = (self.exact_whole()?, other.exact_whole()?);

        let length = left.top().limbs().len().max(right.top().limbs().len()) + 1;

        let limbs: Vec<u32> = twos_complement(left, length)
            .into_iter()
            .zip(twos_complement(right, length))
            .map(|(left, right)| match operation {
                Bitwise::And => left & right,
                Bitwise::Or => left | right,
                Bitwise::Xor => left ^ right,
            })
            .collect();

        Self::fitting(from_twos_complement(limbs))
    }

    pub fn inverted(&self) -> Reckoned {
        self.exact_whole()?;
        self.negated().minus(&Self::whole(1))
    }

    pub fn shifted_up(&self, places: &Self) -> Reckoned {
        let number = self.exact_whole()?;
        let places = shift_of(places)?;

        if number.is_zero() {
            return Ok(Self::whole(0));
        }

        if number.bits() + places > MOST_BITS {
            return Err(Snag::OutOfRange);
        }

        Ok(Self::Exact(Ratio::new(
            number.is_negative(),
            number.top().shifted_up(places),
            Natural::from(1),
        )))
    }

    pub fn shifted_down(&self, places: &Self) -> Reckoned {
        let number = self.exact_whole()?;
        let step = Natural::from(1).shifted_up(shift_of(places)?.min(MOST_BITS));

        let shifted = Ratio::new(number.is_negative(), number.top().clone(), step);

        Ok(Self::Exact(shifted.floored()))
    }

    fn made_whole(&self, exactly: fn(&Ratio) -> Ratio, nearly: fn(f64) -> f64) -> Reckoned {
        const NOISE: f64 = 1e-12;

        match self {
            Self::Exact(ratio) => Ok(Self::Exact(exactly(ratio))),

            Self::Near(number) => {
                let nearest = number.round();
                let is_noise = (number - nearest).abs() <= number.abs().max(1.0) * NOISE;

                let settled = if is_noise { nearest } else { *number };

                Ok(Self::Exact(Ratio::from_integral(nearly(settled))))
            }
        }
    }
}

fn exact_power(base: &Ratio, exponent: &Ratio) -> Option<Ratio> {
    let degree = u32::try_from(exponent.bottom().to_u128()?).ok()?;
    let root = if degree == 1 {
        base.clone()
    } else {
        exact_root(base, degree)?
    };

    let is_one_or_nothing = root.is_whole() && root.bits() <= 1;

    if exponent.is_zero() {
        return Some(Ratio::whole(1));
    }

    if is_one_or_nothing {
        return Some(if root.is_negative() && !exponent.top().is_odd() {
            root.negated()
        } else {
            root
        });
    }

    let times = u32::try_from(exponent.top().to_u128()?).ok()?;

    if root.bits().saturating_mul(u64::from(times)) > MOST_BITS {
        return None;
    }

    let is_negative = root.is_negative() && times % 2 == 1;
    let (top, bottom) = (root.top().power(times), root.bottom().power(times));

    Some(if exponent.is_negative() {
        Ratio::already_reduced(is_negative, bottom, top)
    } else {
        Ratio::already_reduced(is_negative, top, bottom)
    })
}

fn exact_root(number: &Ratio, degree: u32) -> Option<Ratio> {
    const MOST_ROOTED_BITS: u64 = 1024;
    const MOST_DEGREE: u32 = 1024;

    let is_too_much = number.bits() > MOST_ROOTED_BITS || degree == 0 || degree > MOST_DEGREE;

    if is_too_much || number.is_negative() && degree.is_multiple_of(2) {
        return None;
    }

    let (top, bottom) = (number.top().root(degree), number.bottom().root(degree));

    let is_exact = top.power(degree) == *number.top() && bottom.power(degree) == *number.bottom();

    is_exact.then(|| Ratio::already_reduced(number.is_negative(), top, bottom))
}

fn shift_of(places: &Number) -> std::result::Result<u64, Snag> {
    let places = places.exact_whole()?;

    if places.is_negative() {
        return Err(Snag::Undefined);
    }

    places
        .to_i64()
        .map(i64::unsigned_abs)
        .ok_or(Snag::OutOfRange)
}

fn twos_complement(number: &Ratio, length: usize) -> Vec<u32> {
    let magnitude = if number.is_negative() {
        number.top().minus(&Natural::from(1))
    } else {
        number.top().clone()
    };

    let mut limbs = magnitude.limbs().to_vec();

    limbs.resize(length, 0);

    if number.is_negative() {
        for limb in &mut limbs {
            *limb = !*limb;
        }
    }

    limbs
}

fn from_twos_complement(limbs: Vec<u32>) -> Ratio {
    let is_negative = limbs.last().is_some_and(|top| top >> 31 == 1);

    if is_negative {
        let inverted = Natural::from_limbs(limbs.iter().map(|limb| !limb).collect());

        Ratio::natural(inverted.plus(&Natural::from(1))).negated()
    } else {
        Ratio::natural(Natural::from_limbs(limbs))
    }
}
