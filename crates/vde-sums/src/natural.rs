use std::cmp::Ordering;

const LIMB_BITS: u64 = 32;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Natural {
    limbs: Vec<u32>,
}

impl Ord for Natural {
    fn cmp(&self, other: &Self) -> Ordering {
        self.limbs
            .len()
            .cmp(&other.limbs.len())
            .then_with(|| self.limbs.iter().rev().cmp(other.limbs.iter().rev()))
    }
}

impl PartialOrd for Natural {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl From<u128> for Natural {
    fn from(number: u128) -> Self {
        Self::from_limbs(
            (0..4)
                .map(|place| (number >> (32 * place)) as u32)
                .collect(),
        )
    }
}

impl Natural {
    pub fn from_limbs(mut limbs: Vec<u32>) -> Self {
        while limbs.last() == Some(&0) {
            limbs.pop();
        }

        Self { limbs }
    }

    pub fn parsed(digits: impl Iterator<Item = char>, radix: u32) -> Self {
        let mut number = Self::default();

        for digit in digits.filter_map(|digit| digit.to_digit(radix)) {
            number.grow(radix, digit);
        }

        number
    }

    pub fn limbs(&self) -> &[u32] {
        &self.limbs
    }

    pub fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    pub fn is_one(&self) -> bool {
        self.limbs == [1]
    }

    pub fn is_odd(&self) -> bool {
        self.limbs.first().is_some_and(|limb| limb & 1 == 1)
    }

    pub fn bits(&self) -> u64 {
        self.limbs.last().map_or(0, |top| {
            self.limbs.len() as u64 * LIMB_BITS - u64::from(top.leading_zeros())
        })
    }

    pub fn to_u128(&self) -> Option<u128> {
        (self.limbs.len() <= 4).then(|| {
            self.limbs
                .iter()
                .rev()
                .fold(0, |sum, limb| sum << 32 | u128::from(*limb))
        })
    }

    pub fn plus(&self, other: &Self) -> Self {
        let length = self.limbs.len().max(other.limbs.len());

        let mut limbs = Vec::with_capacity(length + 1);
        let mut carried = 0_u64;

        for place in 0..length {
            let sum = u64::from(self.limb(place)) + u64::from(other.limb(place)) + carried;

            limbs.push(sum as u32);
            carried = sum >> 32;
        }

        limbs.push(carried as u32);
        Self::from_limbs(limbs)
    }

    pub fn minus(&self, smaller: &Self) -> Self {
        let mut left = self.clone();

        left.take_away(smaller);
        left
    }

    pub fn times(&self, other: &Self) -> Self {
        let mut limbs = vec![0_u32; self.limbs.len() + other.limbs.len()];

        for (place, limb) in self.limbs.iter().enumerate() {
            let mut carried = 0_u64;

            for (further, factor) in other.limbs.iter().enumerate() {
                let sum = u64::from(*limb) * u64::from(*factor)
                    + u64::from(limbs[place + further])
                    + carried;

                limbs[place + further] = sum as u32;
                carried = sum >> 32;
            }

            limbs[place + other.limbs.len()] = carried as u32;
        }

        Self::from_limbs(limbs)
    }

    pub fn divided(&self, divisor: &Self) -> (Self, Self) {
        if let [small] = divisor.limbs[..] {
            let (quotient, rest) = self.divided_small(small);

            return (quotient, Self::from(u128::from(rest)));
        }

        if divisor.is_zero() || self < divisor {
            return (Self::default(), self.clone());
        }

        let shift = self.bits() - divisor.bits();

        let mut quotient = vec![0_u32; (shift / LIMB_BITS) as usize + 1];
        let mut rest = self.clone();
        let mut step = divisor.shifted_up(shift);

        for place in (0..=shift).rev() {
            if rest >= step {
                rest.take_away(&step);
                quotient[(place / LIMB_BITS) as usize] |= 1 << (place % LIMB_BITS);
            }

            step.halve();
        }

        (Self::from_limbs(quotient), rest)
    }

    pub fn divided_small(&self, divisor: u32) -> (Self, u32) {
        let mut limbs = vec![0_u32; self.limbs.len()];
        let mut rest = 0_u64;

        if divisor != 0 {
            for (place, limb) in self.limbs.iter().enumerate().rev() {
                let taken = rest << 32 | u64::from(*limb);

                limbs[place] = (taken / u64::from(divisor)) as u32;
                rest = taken % u64::from(divisor);
            }
        }

        (Self::from_limbs(limbs), rest as u32)
    }

    pub fn shifted_up(&self, places: u64) -> Self {
        if self.is_zero() {
            return Self::default();
        }

        let (whole, within) = ((places / LIMB_BITS) as usize, places % LIMB_BITS);

        let mut limbs = vec![0_u32; whole];
        let mut carried = 0_u32;

        for limb in &self.limbs {
            let shifted = u64::from(*limb) << within;

            limbs.push(shifted as u32 | carried);
            carried = (shifted >> 32) as u32;
        }

        limbs.push(carried);
        Self::from_limbs(limbs)
    }

    pub fn shifted_down(&self, places: u64) -> Self {
        let (whole, within) = ((places / LIMB_BITS) as usize, places % LIMB_BITS);

        let limbs = (whole..self.limbs.len())
            .map(|place| {
                let pair = u64::from(self.limb(place + 1)) << 32 | u64::from(self.limb(place));

                (pair >> within) as u32
            })
            .collect();

        Self::from_limbs(limbs)
    }

    pub fn common_divisor(&self, other: &Self) -> Self {
        let (mut larger, mut smaller) = (self.clone(), other.clone());

        while !smaller.is_zero() {
            let (_, rest) = larger.divided(&smaller);

            larger = smaller;
            smaller = rest;
        }

        larger
    }

    pub fn power(&self, exponent: u32) -> Self {
        let mut result = Self::from(1);

        for place in (0..u32::BITS - exponent.leading_zeros()).rev() {
            result = result.times(&result);

            if exponent >> place & 1 == 1 {
                result = result.times(self);
            }
        }

        result
    }

    pub fn root(&self, degree: u32) -> Self {
        if degree < 2 || self.bits() < 2 {
            return self.clone();
        }

        let mut guess = Self::from(1).shifted_up(self.bits().div_ceil(u64::from(degree)));

        loop {
            let (share, _) = self.divided(&guess.power(degree - 1));
            let (next, _) = guess
                .times(&Self::from(u128::from(degree - 1)))
                .plus(&share)
                .divided_small(degree);

            if next >= guess {
                return guess;
            }

            guess = next;
        }
    }

    pub fn written(&self, radix: u32) -> String {
        let (mut chunk, mut width) = (radix, 1);

        while let Some(next) = chunk.checked_mul(radix) {
            chunk = next;
            width += 1;
        }

        let mut left = self.clone();
        let mut digits = Vec::new();

        while !left.is_zero() {
            let (quotient, mut rest) = left.divided_small(chunk);

            for _ in 0..width {
                digits.extend(char::from_digit(rest % radix, radix));
                rest /= radix;
            }

            left = quotient;
        }

        let written: String = digits
            .iter()
            .rev()
            .skip_while(|digit| **digit == '0')
            .collect();

        if written.is_empty() {
            "0".to_owned()
        } else {
            written
        }
    }

    fn limb(&self, place: usize) -> u32 {
        self.limbs.get(place).copied().unwrap_or(0)
    }

    fn grow(&mut self, factor: u32, added: u32) {
        let mut carried = u64::from(added);

        for limb in &mut self.limbs {
            let sum = u64::from(*limb) * u64::from(factor) + carried;

            *limb = sum as u32;
            carried = sum >> 32;
        }

        if carried != 0 {
            self.limbs.push(carried as u32);
        }
    }

    fn take_away(&mut self, smaller: &Self) {
        let mut borrowed = false;

        for (place, limb) in self.limbs.iter_mut().enumerate() {
            let (first, under) = limb.overflowing_sub(smaller.limb(place));
            let (second, further) = first.overflowing_sub(u32::from(borrowed));

            *limb = second;
            borrowed = under || further;
        }

        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
    }

    fn halve(&mut self) {
        let mut carried = 0;

        for limb in self.limbs.iter_mut().rev() {
            let lowest = *limb & 1;

            *limb = *limb >> 1 | carried << 31;
            carried = lowest;
        }

        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Natural;

    fn parsed(digits: &str) -> Natural {
        Natural::parsed(digits.chars(), 10)
    }

    #[test]
    fn a_number_is_written_as_it_was_read_in_every_radix() {
        let number = parsed("340282366920938463463374607431768211457000000000000000000007");

        assert_eq!(
            number.written(10),
            "340282366920938463463374607431768211457000000000000000000007"
        );

        for radix in [2, 8, 16] {
            let written = number.written(radix);

            assert_eq!(Natural::parsed(written.chars(), radix), number, "{radix}");
        }

        assert_eq!(Natural::default().written(10), "0");
    }

    #[test]
    fn a_quotient_and_its_rest_make_the_number_again() {
        let numbers = [
            "1",
            "7",
            "4294967296",
            "18446744073709551617",
            "123456789012345678901234567890123456789",
            "99999999999999999999999999999999999999999999999999999999",
        ];

        for number in numbers {
            for divisor in numbers {
                let (number, divisor) = (parsed(number), parsed(divisor));

                let (quotient, rest) = number.divided(&divisor);

                assert!(rest < divisor);
                assert_eq!(quotient.times(&divisor).plus(&rest), number);
                assert_eq!(number.plus(&divisor).minus(&divisor), number);
            }
        }
    }

    #[test]
    fn a_root_is_the_largest_whole_number_that_stays_below() {
        let number = parsed("1000000000000000000000000000000000000000000000001");

        for degree in [2, 3, 5, 17, 1000] {
            let root = number.root(degree);

            assert!(root.power(degree) <= number, "{degree}");
            assert!(
                root.plus(&Natural::from(1)).power(degree) > number,
                "{degree}"
            );
        }
    }
}
