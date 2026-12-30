const PARTS_OF_ONE: u32 = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scale(u32);

impl Scale {
    pub const ONE: Self = Self(PARTS_OF_ONE);

    pub const fn from_parts(parts: u32) -> Option<Self> {
        if parts == 0 { None } else { Some(Self(parts)) }
    }

    pub fn to_physical(self, logical: i32) -> i32 {
        let scaled = f64::from(logical) * f64::from(self.0) / f64::from(PARTS_OF_ONE);

        scaled.round() as i32
    }
}

#[cfg(test)]
mod tests {
    use super::Scale;

    #[test]
    fn a_length_is_scaled_to_the_nearest_pixel() {
        let one_and_a_quarter = Scale::from_parts(150).unwrap();

        assert_eq!(Scale::ONE.to_physical(7), 7);
        assert_eq!(one_and_a_quarter.to_physical(10), 13);
        assert_eq!(one_and_a_quarter.to_physical(100), 125);
    }

    #[test]
    fn nothing_is_scaled_to_nothing() {
        assert_eq!(Scale::from_parts(0), None);
    }
}
