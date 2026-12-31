use std::f32::consts::FRAC_PI_4;

use vde_core::Size;

use crate::marks::{At, Tool};

impl Tool {
    pub fn held_straight(self, from: At, to: At, whole: Size) -> At {
        match self {
            Self::Line | Self::Arrow | Self::Pen | Self::Highlighter => straight(from, to),

            Self::Box | Self::Ellipse | Self::Pixelate | Self::Blur | Self::Crop => {
                square(from, to, whole)
            }

            Self::Select | Self::Text | Self::Number => to,
        }
    }
}

pub fn straight(from: At, to: At) -> At {
    let (across, down) = (to.x - from.x, to.y - from.y);

    let angle = (down.atan2(across) / FRAC_PI_4).round() * FRAC_PI_4;
    let length = across * angle.cos() + down * angle.sin();

    from.moved(length * angle.cos(), length * angle.sin())
}

pub fn square(from: At, to: At, whole: Size) -> At {
    let room = |from: f32, by: f32, whole: i32| {
        if by < 0.0 { from } else { whole as f32 - from }
    };
    let (across, down) = (to.x - from.x, to.y - from.y);

    let side = across
        .abs()
        .max(down.abs())
        .min(room(from.x, across, whole.width))
        .min(room(from.y, down, whole.height))
        .max(0.0);

    from.moved(side.copysign(across), side.copysign(down))
}

pub fn along_one_way((across, down): (f32, f32)) -> (f32, f32) {
    if across.abs() >= down.abs() {
        (across, 0.0)
    } else {
        (0.0, down)
    }
}

pub fn as_wide_for_its_height(still: At, corner: At, to: At) -> At {
    let (wide, tall) = (corner.x - still.x, corner.y - still.y);

    if wide == 0.0 || tall == 0.0 {
        return to;
    }

    let share = ((to.x - still.x) / wide).max((to.y - still.y) / tall);

    still.moved(wide * share, tall * share)
}

#[cfg(test)]
mod tests {
    use vde_core::Size;

    use super::{along_one_way, as_wide_for_its_height, square, straight};
    use crate::marks::At;

    const WHOLE: Size = Size {
        width: 600,
        height: 400,
    };

    fn is_near(at: At, x: f32, y: f32) -> bool {
        at.distance(At::new(x, y)) < 0.01
    }

    #[test]
    fn a_line_goes_level_upright_or_halfway_between() {
        let from = At::new(100.0, 100.0);

        assert!(is_near(straight(from, At::new(200.0, 110.0)), 200.0, 100.0));
        assert!(is_near(straight(from, At::new(95.0, 20.0)), 100.0, 20.0));
        assert!(is_near(straight(from, At::new(160.0, 140.0)), 150.0, 150.0));
        assert!(is_near(straight(from, from), 100.0, 100.0));
    }

    #[test]
    fn a_square_is_as_large_as_the_longer_side_and_stays_on_the_picture() {
        let from = At::new(500.0, 300.0);

        assert!(is_near(
            square(from, At::new(440.0, 280.0), WHOLE),
            440.0,
            240.0
        ));
        assert!(is_near(
            square(from, At::new(560.0, 390.0), WHOLE),
            590.0,
            390.0
        ));
        assert!(is_near(
            square(from, At::new(650.0, 390.0), WHOLE),
            600.0,
            400.0
        ));
    }

    #[test]
    fn what_is_moved_keeps_to_one_way_and_what_is_sized_keeps_its_shape() {
        assert_eq!(along_one_way((30.0, -8.0)), (30.0, 0.0));
        assert_eq!(along_one_way((3.0, -8.0)), (0.0, -8.0));

        let (still, corner) = (At::new(100.0, 100.0), At::new(200.0, 150.0));

        assert!(is_near(
            as_wide_for_its_height(still, corner, At::new(300.0, 120.0)),
            300.0,
            200.0
        ));
    }
}
