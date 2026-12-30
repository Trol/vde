use crate::geometry::{Rect, Size};

const PARTS_OF_ONE: u32 = 120;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct Scale(u32);

impl Scale {
    pub const ONE: Self = Self(PARTS_OF_ONE);

    pub const fn from_parts(parts: u32) -> Option<Self> {
        if parts == 0 { None } else { Some(Self(parts)) }
    }

    pub fn nearest(factor: f64) -> Option<Self> {
        const LEAST: f64 = 0.5;
        const MOST: f64 = 8.0;

        (LEAST..=MOST)
            .contains(&factor)
            .then(|| Self((factor * f64::from(PARTS_OF_ONE)).round() as u32))
    }

    pub fn fitting(pixels: Size, millimetres: Size) -> Self {
        const TOLD_FOR_A_SHAPE: [(i32, i32); 4] =
            [(160, 90), (160, 100), (1600, 900), (1600, 1000)];
        const MILLIMETRES_OF_AN_INCH: f64 = 25.4;
        const INCHES_OF_A_LAPTOP: f64 = 20.0;
        const PIXELS_OF_AN_INCH_NEAR: f64 = 135.0;
        const PIXELS_OF_AN_INCH_FAR: f64 = 110.0;
        const STEP: f64 = 0.25;

        let diagonal = |size: Size| f64::from(size.width).hypot(f64::from(size.height));
        let inches = diagonal(millimetres) / MILLIMETRES_OF_AN_INCH;
        let is_told = millimetres.width > 0
            && millimetres.height > 0
            && !TOLD_FOR_A_SHAPE.contains(&(millimetres.width, millimetres.height));

        if !is_told {
            return Self::ONE;
        }

        let comfortable = if inches < INCHES_OF_A_LAPTOP {
            PIXELS_OF_AN_INCH_NEAR
        } else {
            PIXELS_OF_AN_INCH_FAR
        };
        let factor = diagonal(pixels) / inches / comfortable;

        Self::nearest(((factor / STEP).round() * STEP).clamp(1.0, 3.0)).unwrap_or(Self::ONE)
    }

    pub const fn parts(self) -> u32 {
        self.0
    }

    pub fn factor(self) -> f64 {
        f64::from(self.0) / f64::from(PARTS_OF_ONE)
    }

    pub const fn whole(self) -> i32 {
        self.0.div_ceil(PARTS_OF_ONE) as i32
    }

    pub fn to_physical(self, logical: i32) -> i32 {
        (f64::from(logical) * self.factor()).round() as i32
    }

    pub fn covered(self, pixels: Size) -> Size {
        let covered = |length: i32| (f64::from(length) / self.factor()).ceil() as i32;

        Size {
            width: covered(pixels.width),
            height: covered(pixels.height),
        }
    }

    pub fn area(self, logical: Rect) -> Rect {
        Rect::new(
            self.to_physical(logical.origin.x),
            self.to_physical(logical.origin.y),
            self.to_physical(logical.size.width),
            self.to_physical(logical.size.height),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::Scale;
    use crate::geometry::{Rect, Size};

    const fn size(width: i32, height: i32) -> Size {
        Size { width, height }
    }

    #[test]
    fn a_length_is_scaled_to_the_nearest_pixel() {
        let one_and_a_quarter = Scale::from_parts(150).unwrap();

        assert_eq!(Scale::ONE.to_physical(7), 7);
        assert_eq!(one_and_a_quarter.to_physical(10), 13);
        assert_eq!(one_and_a_quarter.to_physical(100), 125);
    }

    #[test]
    fn a_window_is_as_large_in_pixels_wherever_it_is() {
        let scale = Scale::nearest(1.5).unwrap();
        let sizes = (0..4).map(|x| scale.area(Rect::new(x, 0, 101, 33)).size);

        assert!(sizes.into_iter().all(|found| found == size(152, 50)));
    }

    #[test]
    fn a_screen_is_covered_to_its_last_pixel() {
        for parts in 60..=360 {
            let scale = Scale::from_parts(parts).unwrap();

            for pixels in [size(2560, 1440), size(1920, 1080), size(1366, 768)] {
                let covered = scale.covered(pixels);

                assert!(scale.to_physical(covered.width) >= pixels.width);
                assert!(scale.to_physical(covered.height) >= pixels.height);
            }
        }
    }

    #[test]
    fn nothing_is_scaled_to_nothing_nor_beyond_all_measure() {
        assert_eq!(Scale::from_parts(0), None);

        for factor in [0.0, -1.0, 0.1, 9.0, f64::NAN, f64::INFINITY] {
            assert_eq!(Scale::nearest(factor), None);
        }
    }

    #[test]
    fn a_program_that_knows_whole_scales_draws_no_less_than_is_shown() {
        assert_eq!(Scale::ONE.whole(), 1);
        assert_eq!(Scale::nearest(1.25).unwrap().whole(), 2);
        assert_eq!(Scale::nearest(2.0).unwrap().whole(), 2);
    }

    #[test]
    fn a_dense_screen_is_scaled_and_one_of_unknown_size_is_not() {
        let screens = [
            ((1920, 1080), (530, 300), 1.0),
            ((2560, 1440), (600, 340), 1.0),
            ((3840, 2160), (600, 340), 1.5),
            ((3840, 2160), (700, 390), 1.25),
            ((3840, 2160), (1430, 800), 1.0),
            ((2880, 1800), (290, 180), 1.75),
            ((1920, 1080), (340, 190), 1.0),
            ((3840, 2160), (0, 0), 1.0),
            ((1920, 1080), (160, 90), 1.0),
        ];

        for ((width, height), (across, down), factor) in screens {
            assert_eq!(
                Scale::fitting(size(width, height), size(across, down)),
                Scale::nearest(factor).unwrap(),
                "{width}x{height} on {across}x{down} mm"
            );
        }
    }
}
