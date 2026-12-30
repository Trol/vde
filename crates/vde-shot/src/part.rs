use vde_core::{Pixels, Rect, Size};
use vde_toolkit::wayland::{SeenWindow, Taken};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Share {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Share {
    pub const WHOLE: Self = Self {
        left: 0.0,
        top: 0.0,
        right: 1.0,
        bottom: 1.0,
    };

    pub const fn between(from: (f32, f32), to: (f32, f32)) -> Self {
        Self {
            left: from.0.min(to.0),
            top: from.1.min(to.1),
            right: from.0.max(to.0),
            bottom: from.1.max(to.1),
        }
    }

    pub fn holds(&self, (x, y): (f32, f32)) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    pub fn of(self, whole: Size) -> Rect {
        let along = |share: f32, length: i32| {
            ((f64::from(share) * f64::from(length)).round() as i32).clamp(0, length)
        };
        let (left, right) = (
            along(self.left, whole.width),
            along(self.right, whole.width),
        );
        let (top, bottom) = (
            along(self.top, whole.height),
            along(self.bottom, whole.height),
        );

        Rect::new(left, top, right - left, bottom - top)
    }
}

pub fn windows_on(taken: &Taken, seen: &[SeenWindow]) -> Vec<(Share, bool)> {
    let size = taken.pixels.size;
    let share = |at: i32, length: i32| (at as f32 / length.max(1) as f32).clamp(0.0, 1.0);

    seen.iter()
        .filter(|window| window.screen == taken.name)
        .map(|window| {
            let area = window.area;

            (
                Share {
                    left: share(area.origin.x, size.width),
                    top: share(area.origin.y, size.height),
                    right: share(area.right(), size.width),
                    bottom: share(area.bottom(), size.height),
                },
                window.is_active,
            )
        })
        .filter(|(share, _)| share.right > share.left && share.bottom > share.top)
        .collect()
}

pub fn cut(pixels: &Pixels, part: Rect) -> Pixels {
    let mut cut = Pixels::clear(part.size);
    let row = part.size.width.max(0) as usize * Pixels::BYTES_OF_ONE;
    let whole = pixels.size.width.max(0) as usize * Pixels::BYTES_OF_ONE;

    if row == 0 {
        return cut;
    }

    for (at, to) in cut.bytes.chunks_exact_mut(row).enumerate() {
        let from =
            (part.origin.y as usize + at) * whole + part.origin.x as usize * Pixels::BYTES_OF_ONE;

        to.copy_from_slice(&pixels.bytes[from..from + row]);
    }

    cut
}

pub fn colour_at(pixels: &Pixels, (x, y): (i32, i32)) -> Option<[u8; 3]> {
    let Size { width, height } = pixels.size;

    if !(0..width).contains(&x) || !(0..height).contains(&y) {
        return None;
    }

    let at = (y as usize * width as usize + x as usize) * Pixels::BYTES_OF_ONE;
    let [blue, green, red] = pixels.bytes[at..at + 3] else {
        return None;
    };

    Some([red, green, blue])
}

#[cfg(test)]
mod tests {
    use vde_core::{Pixels, Rect, Size};

    use super::{Share, colour_at, cut};

    fn numbered(width: i32, height: i32) -> Pixels {
        Pixels {
            size: Size { width, height },
            bytes: (0..width * height)
                .flat_map(|at| [at as u8, 1, 2, 255])
                .collect(),
        }
    }

    #[test]
    fn a_part_is_cut_out_of_a_picture() {
        let part = cut(&numbered(5, 4), Rect::new(1, 2, 3, 2));
        let first: Vec<u8> = part.bytes.iter().step_by(4).copied().collect();

        assert_eq!(first, [11, 12, 13, 16, 17, 18]);
        assert_eq!(cut(&numbered(5, 4), Rect::new(1, 1, 0, 3)).bytes.len(), 0);
    }

    #[test]
    fn a_colour_is_read_where_there_is_one() {
        let pixels = numbered(5, 4);

        assert_eq!(colour_at(&pixels, (2, 1)), Some([2, 1, 7]));
        assert_eq!(colour_at(&pixels, (5, 0)), None);
        assert_eq!(colour_at(&pixels, (0, -1)), None);
    }

    #[test]
    fn a_share_is_the_same_whichever_corner_it_was_drawn_from() {
        let whole = Size {
            width: 200,
            height: 100,
        };
        let share = Share::between((0.75, 0.2), (0.25, 0.8));

        assert_eq!(share, Share::between((0.25, 0.8), (0.75, 0.2)));
        assert_eq!(share.of(whole), Rect::new(50, 20, 100, 60));
        assert_eq!(Share::WHOLE.of(whole), Rect::new(0, 0, 200, 100));
        assert!(share.holds((0.5, 0.5)) && !share.holds((0.5, 0.9)));
    }
}
