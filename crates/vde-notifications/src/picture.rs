use vde_core::{Pixels, Size};
use vde_toolkit::Art;

pub const LARGEST: u32 = 668;
pub const BADGE: u32 = 32;

const FACE: i32 = 80;
const VIEW: Size = Size {
    width: 668,
    height: 264,
};

pub fn art_of(pixels: &Pixels, is_round: bool) -> Art {
    const NARROWEST_VIEW: i32 = 200;
    const LOWEST_VIEW: i32 = 60;

    let Size { width, height } = pixels.size;

    let is_wide =
        width >= NARROWEST_VIEW && height >= LOWEST_VIEW && width * 10 >= height.saturating_mul(13);

    if is_wide {
        view_of(pixels)
    } else {
        face_of(pixels, is_round)
    }
}

pub fn face_of(pixels: &Pixels, is_round: bool) -> Art {
    let Size { width, height } = pixels.size;

    let side = width.min(height).max(1);
    let square = cut_out(
        pixels,
        (width - side) / 2,
        (height - side) / 2,
        Size {
            width: side,
            height: side,
        },
    );
    let mut face = no_larger_than(
        square,
        Size {
            width: FACE,
            height: FACE,
        },
    );

    let across = face.size.width as f32;

    round_off(
        &mut face,
        if is_round { across / 2.0 } else { across * 0.2 },
    );

    Art {
        picture: face.into(),
        is_wide: false,
    }
}

fn view_of(pixels: &Pixels) -> Art {
    let Size { width, height } = pixels.size;

    let fits_across = width * VIEW.height <= height * VIEW.width;
    let kept = if fits_across {
        Size {
            width,
            height: (width * VIEW.height / VIEW.width).max(1),
        }
    } else {
        Size {
            width: (height * VIEW.width / VIEW.height).max(1),
            height,
        }
    };
    let cut = cut_out(
        pixels,
        (width - kept.width) / 2,
        (height - kept.height) / 2,
        kept,
    );
    let mut view = no_larger_than(cut, VIEW);

    let corner = view.size.width as f32 * 8.0 / 334.0;

    round_off(&mut view, corner);

    Art {
        picture: view.into(),
        is_wide: true,
    }
}

fn no_larger_than(pixels: Pixels, most: Size) -> Pixels {
    if pixels.size.width <= most.width && pixels.size.height <= most.height {
        pixels
    } else {
        vde_picture::scaled(&pixels, most)
    }
}

fn cut_out(pixels: &Pixels, left: i32, top: i32, size: Size) -> Pixels {
    let mut cut = Pixels::clear(size);
    let stride = pixels.size.width.max(0) as usize * Pixels::BYTES_OF_ONE;
    let across = size.width.max(0) as usize * Pixels::BYTES_OF_ONE;
    let from = left.max(0) as usize * Pixels::BYTES_OF_ONE;

    for (row, into) in cut.bytes.chunks_exact_mut(across.max(1)).enumerate() {
        let start = (top.max(0) as usize + row) * stride + from;

        if let Some(source) = pixels.bytes.get(start..start + across) {
            into.copy_from_slice(source);
        }
    }

    cut
}

fn round_off(pixels: &mut Pixels, corner: f32) {
    let Size { width, height } = pixels.size;

    let (wide, tall) = (width as f32, height as f32);

    let corner = corner.min(wide / 2.0).min(tall / 2.0);
    let across = width.max(1) as usize * Pixels::BYTES_OF_ONE;

    for (y, row) in pixels.bytes.chunks_exact_mut(across).enumerate() {
        let down = y as f32 + 0.5;
        let below = (corner - down).max(down - (tall - corner)).max(0.0);

        if below == 0.0 {
            continue;
        }

        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let along = x as f32 + 0.5;
            let beside = (corner - along).max(along - (wide - corner)).max(0.0);

            if beside == 0.0 {
                continue;
            }

            let covered = (corner - beside.hypot(below) + 0.5).clamp(0.0, 1.0);

            for part in pixel {
                *part = (f32::from(*part) * covered).round() as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use vde_core::{Pixels, Size};

    use super::{art_of, face_of};

    fn white(width: i32, height: i32) -> Pixels {
        let mut pixels = Pixels::clear(Size { width, height });

        pixels.bytes.fill(u8::MAX);
        pixels
    }

    #[test]
    fn a_wide_picture_is_shown_whole_across_and_a_square_one_as_a_face() {
        let view = art_of(&white(668, 376), false);
        let face = art_of(&white(300, 300), true);
        let small = art_of(&white(48, 32), false);

        assert!(view.is_wide);
        assert_eq!(
            (view.picture.size.width, view.picture.size.height),
            (668, 264)
        );
        assert!(!face.is_wide);
        assert_eq!(
            (face.picture.size.width, face.picture.size.height),
            (80, 80)
        );
        assert!(!small.is_wide);
        assert_eq!(small.picture.size.width, small.picture.size.height);
    }

    #[test]
    fn the_corners_of_a_face_are_cut_round_and_its_middle_is_kept() {
        let face = face_of(&white(80, 80), true);
        let at = |x: usize, y: usize| face.picture.bytes[(y * 80 + x) * 4 + 3];

        assert_eq!(at(0, 0), 0);
        assert_eq!(at(79, 79), 0);
        assert_eq!(at(40, 40), u8::MAX);
        assert_eq!(at(40, 1), u8::MAX);
    }
}
