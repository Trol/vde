use vde_core::{Point, Rect, Scale, Size};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Density(Scale);

impl Default for Density {
    fn default() -> Self {
        Self::ONE
    }
}

impl Density {
    pub const ONE: Self = Self(Scale::ONE);

    pub fn of_the_densest(screens: impl IntoIterator<Item = Scale>) -> Self {
        Self(screens.into_iter().fold(Scale::ONE, Scale::max))
    }

    pub const fn parts(self) -> u32 {
        self.0.parts()
    }

    pub fn pixels(self, length: i32) -> i32 {
        self.0.to_physical(length)
    }

    pub fn point_in_pixels(self, point: Point) -> Point {
        Point {
            x: self.pixels(point.x),
            y: self.pixels(point.y),
        }
    }

    pub fn size_in_pixels(self, size: Size) -> Size {
        Size {
            width: self.pixels(size.width),
            height: self.pixels(size.height),
        }
    }

    pub fn area_in_pixels(self, area: Rect) -> Rect {
        self.0.area(area)
    }

    pub fn exactly_in_pixels(self, (x, y): (f64, f64)) -> (f64, f64) {
        let factor = self.0.factor();

        (x * factor, y * factor)
    }

    pub fn exactly_in_lengths(self, (x, y): (f64, f64)) -> (f64, f64) {
        let factor = self.0.factor();

        (x / factor, y / factor)
    }

    pub fn nearest(self, pixels: i32) -> i32 {
        (f64::from(pixels) / self.0.factor()).round() as i32
    }

    pub fn nearest_point(self, pixels: Point) -> Point {
        Point {
            x: self.nearest(pixels.x),
            y: self.nearest(pixels.y),
        }
    }

    pub fn fitting(self, pixels: i32) -> i32 {
        if pixels < 0 {
            return -self.covering(pixels.saturating_neg());
        }

        let mut length = self.nearest(pixels);

        while length > 0 && self.pixels(length) > pixels {
            length -= 1;
        }

        while length < i32::MAX && self.pixels(length + 1) <= pixels {
            length += 1;
        }

        length
    }

    pub fn covering(self, pixels: i32) -> i32 {
        if pixels < 0 {
            return -self.fitting(pixels.saturating_neg());
        }

        let mut length = self.nearest(pixels);

        while length < i32::MAX && self.pixels(length) < pixels {
            length += 1;
        }

        while length > 0 && self.pixels(length - 1) >= pixels {
            length -= 1;
        }

        length
    }

    pub fn covering_size(self, pixels: Size) -> Size {
        Size {
            width: self.covering(pixels.width),
            height: self.covering(pixels.height),
        }
    }

    pub fn fitting_size(self, pixels: Size) -> Size {
        Size {
            width: self.fitting(pixels.width),
            height: self.fitting(pixels.height),
        }
    }

    pub fn within(self, pixels: Rect) -> Rect {
        let left = self.covering(pixels.origin.x);
        let top = self.covering(pixels.origin.y);

        Rect::new(
            left,
            top,
            self.fitting(pixels.right()) - left,
            self.fitting(pixels.bottom()) - top,
        )
    }

    pub fn shown_on(self, screen: Scale, pixels: i32) -> i32 {
        (f64::from(pixels) * f64::from(screen.parts()) / f64::from(self.parts())).round() as i32
    }
}

#[cfg(test)]
mod tests {
    use vde_core::{Rect, Scale};

    use super::Density;

    fn density(parts: u32) -> Density {
        Density(Scale::from_parts(parts).unwrap())
    }

    #[test]
    fn a_length_that_goes_to_the_x_server_comes_back_as_it_was() {
        for parts in 120..=480 {
            let density = density(parts);

            for length in (-700..700).chain([2560, 3413, 7680, 65_536]) {
                let pixels = density.pixels(length);

                assert_eq!(density.nearest(pixels), length, "{parts}");
                assert_eq!(density.fitting(pixels), length, "{parts}");
                assert_eq!(density.covering(pixels), length, "{parts}");
            }
        }
    }

    #[test]
    fn what_a_program_chose_is_covered_and_never_cut() {
        for parts in 120..=480 {
            let density = density(parts);

            for pixels in 0..900 {
                let covering = density.covering(pixels);
                let fitting = density.fitting(pixels);

                assert!(density.pixels(covering) >= pixels);
                assert!(covering == 0 || density.pixels(covering - 1) < pixels);
                assert!(density.pixels(fitting) <= pixels);
                assert!(density.pixels(fitting + 1) > pixels);
            }
        }
    }

    #[test]
    fn a_part_that_hides_what_is_below_is_never_more_than_it_was() {
        assert_eq!(
            density(240).within(Rect::new(1, 1, 9, 9)),
            Rect::new(1, 1, 4, 4)
        );
        assert_eq!(
            Density::ONE.within(Rect::new(3, -2, 9, 9)),
            Rect::new(3, -2, 9, 9)
        );
    }

    #[test]
    fn the_densest_screen_counts_and_none_is_thinner_than_one() {
        let scale = |parts| Scale::from_parts(parts).unwrap();

        assert_eq!(
            Density::of_the_densest([scale(120), scale(240), scale(150)]),
            density(240)
        );
        assert_eq!(Density::of_the_densest([scale(60)]), Density::ONE);
        assert_eq!(Density::of_the_densest([]), Density::ONE);
    }

    #[test]
    fn a_picture_is_shown_as_it_is_on_the_screen_it_was_drawn_for_and_smaller_on_others() {
        let two = density(240);

        assert_eq!(two.shown_on(Scale::from_parts(240).unwrap(), 601), 601);
        assert_eq!(two.shown_on(Scale::ONE, 601), 301);
        assert_eq!(
            density(180).shown_on(Scale::from_parts(180).unwrap(), 1001),
            1001
        );
    }
}
