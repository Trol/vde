use vde_core::{Pixels, Size};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Turn {
    pub(crate) swaps_sides: bool,
    mirrors_across: bool,
    mirrors_down: bool,
}

impl Turn {
    pub(crate) const fn of(orientation: u32) -> Self {
        let (swaps_sides, mirrors_across, mirrors_down) = match orientation {
            2 => (false, true, false),
            3 => (false, true, true),
            4 => (false, false, true),
            5 => (true, false, false),
            6 => (true, false, true),
            7 => (true, true, true),
            8 => (true, true, false),
            _ => (false, false, false),
        };

        Self {
            swaps_sides,
            mirrors_across,
            mirrors_down,
        }
    }

    pub(crate) fn applied(self, pixels: Pixels) -> Pixels {
        if self == Self::default() {
            return pixels;
        }

        let Size { width, height } = pixels.size;
        let size = if self.swaps_sides {
            Size {
                width: height,
                height: width,
            }
        } else {
            pixels.size
        };

        let (wide, tall) = (width as usize, height as usize);
        let row = size.width as usize;
        let from = pixels.bytes.as_chunks::<4>().0;
        let mut turned = Pixels::clear(size);

        for (place, pixel) in turned.bytes.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (place % row, place / row);
            let (mut across, mut down) = if self.swaps_sides { (y, x) } else { (x, y) };

            if self.mirrors_across {
                across = wide - 1 - across;
            }

            if self.mirrors_down {
                down = tall - 1 - down;
            }

            *pixel = from[down * wide + across];
        }

        turned
    }
}

#[cfg(test)]
mod tests {
    use vde_core::{Pixels, Size};

    use super::Turn;

    #[test]
    fn each_orientation_a_camera_writes_stands_the_picture_up() {
        let stored = Pixels {
            size: Size {
                width: 3,
                height: 2,
            },
            bytes: (1..=6).flat_map(|number| [number; 4]).collect(),
        };
        let seen = |orientation| {
            let turned = Turn::of(orientation).applied(stored.clone());
            let numbers: Vec<u8> = turned.bytes.iter().copied().step_by(4).collect();

            (turned.size.width, numbers)
        };

        assert_eq!(seen(0), (3, vec![1, 2, 3, 4, 5, 6]));
        assert_eq!(seen(1), (3, vec![1, 2, 3, 4, 5, 6]));
        assert_eq!(seen(2), (3, vec![3, 2, 1, 6, 5, 4]));
        assert_eq!(seen(3), (3, vec![6, 5, 4, 3, 2, 1]));
        assert_eq!(seen(4), (3, vec![4, 5, 6, 1, 2, 3]));
        assert_eq!(seen(5), (2, vec![1, 4, 2, 5, 3, 6]));
        assert_eq!(seen(6), (2, vec![4, 1, 5, 2, 6, 3]));
        assert_eq!(seen(7), (2, vec![6, 3, 5, 2, 4, 1]));
        assert_eq!(seen(8), (2, vec![3, 6, 2, 5, 1, 4]));
        assert_eq!(seen(9), (3, vec![1, 2, 3, 4, 5, 6]));
    }
}
