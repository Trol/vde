use crate::{Point, Rect, Size};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sides {
    pub left: bool,
    pub top: bool,
    pub right: bool,
    pub bottom: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Edge(Sides),
    Inside,
    Outside,
}

impl Sides {
    pub const fn shape(self) -> &'static str {
        match (self.left || self.right, self.top || self.bottom) {
            (true, true) if self.left == self.top => "nwse-resize",
            (true, true) => "nesw-resize",
            (true, false) => "ew-resize",
            _ => "ns-resize",
        }
    }
}

pub fn spot_of(frame: Rect, (x, y): (f32, f32), reach: f32) -> Spot {
    let (left, top) = (frame.origin.x as f32, frame.origin.y as f32);
    let (right, bottom) = (frame.right() as f32, frame.bottom() as f32);

    let is_beside =
        (left - reach..=right + reach).contains(&x) && (top - reach..=bottom + reach).contains(&y);

    if !is_beside {
        return Spot::Outside;
    }

    let is_between = |at: f32, from: f32, to: f32| (from..to).contains(&at);
    let inwards = |length: f32| reach.min(length / 4.0);
    let (across, down) = (inwards(right - left), inwards(bottom - top));

    let sides = Sides {
        left: x < left + across,
        top: y < top + down,
        right: x > right - across,
        bottom: y > bottom - down,
    };

    if sides != Sides::default() {
        Spot::Edge(sides)
    } else if is_between(x, left, right) && is_between(y, top, bottom) {
        Spot::Inside
    } else {
        Spot::Outside
    }
}

pub fn moved(frame: Rect, (across, down): (i32, i32), whole: Size) -> Rect {
    let kept = |at: i32, length: i32, whole: i32| at.clamp(0, (whole - length).max(0));

    Rect {
        origin: Point {
            x: kept(frame.origin.x + across, frame.size.width, whole.width),
            y: kept(frame.origin.y + down, frame.size.height, whole.height),
        },
        ..frame
    }
}

pub fn sized(frame: Rect, sides: Sides, (across, down): (i32, i32), whole: Size) -> Rect {
    let turned = |from: i32, to: i32, starts: bool, ends: bool, by: i32, whole: i32| {
        let from = (if starts { from + by } else { from }).clamp(0, whole);
        let to = (if ends { to + by } else { to }).clamp(0, whole);

        if from == to {
            (from.min(whole - 1), from.min(whole - 1) + 1)
        } else {
            (from.min(to), from.max(to))
        }
    };
    let (left, right) = turned(
        frame.origin.x,
        frame.right(),
        sides.left,
        sides.right,
        across,
        whole.width,
    );
    let (top, bottom) = turned(
        frame.origin.y,
        frame.bottom(),
        sides.top,
        sides.bottom,
        down,
        whole.height,
    );

    Rect::new(left, top, right - left, bottom - top)
}

pub fn sized_in_shape(
    frame: Rect,
    sides: Sides,
    (across, down): (i32, i32),
    whole: Size,
    shape: f64,
) -> Rect {
    let along = |from: i32, length: i32, starts: bool, ends: bool, by: i32, whole: i32| {
        let (from, length, by, whole) = (
            f64::from(from),
            f64::from(length),
            f64::from(by),
            f64::from(whole),
        );

        match (starts, ends) {
            (true, _) => (length - by, from + length),
            (_, true) => (length + by, whole - from),

            _ => {
                let middle = from + length / 2.0;

                (length, 2.0 * middle.min(whole - middle))
            }
        }
    };
    let Rect { origin, size } = frame;

    let (width, room_across) = along(
        origin.x,
        size.width,
        sides.left,
        sides.right,
        across,
        whole.width,
    );
    let (height, room_down) = along(
        origin.y,
        size.height,
        sides.top,
        sides.bottom,
        down,
        whole.height,
    );

    let wished = match (sides.left || sides.right, sides.top || sides.bottom) {
        (true, true) => width.max(height * shape),
        (true, false) => width,
        _ => height * shape,
    };
    let width = wished.min(room_across).min(room_down * shape).max(1.0);
    let height = (width / shape).max(1.0);

    let placed = |from: i32, length: i32, to: f64, starts: bool, ends: bool| {
        let (from, length) = (f64::from(from), f64::from(length));

        if starts {
            from + length - to
        } else if ends {
            from
        } else {
            from + (length - to) / 2.0
        }
    };

    within(
        (
            placed(origin.x, size.width, width, sides.left, sides.right),
            placed(origin.y, size.height, height, sides.top, sides.bottom),
        ),
        (width, height),
        whole,
    )
}

pub fn largest_in_shape(around: Rect, whole: Size, shape: f64) -> Rect {
    let width = f64::from(whole.width).min(f64::from(whole.height) * shape);
    let height = width / shape;
    let middle = |from: i32, length: i32| f64::from(from) + f64::from(length) / 2.0;

    within(
        (
            middle(around.origin.x, around.size.width) - width / 2.0,
            middle(around.origin.y, around.size.height) - height / 2.0,
        ),
        (width, height),
        whole,
    )
}

fn within((left, top): (f64, f64), (width, height): (f64, f64), whole: Size) -> Rect {
    let along = |from: f64, length: f64, whole: i32| {
        let length = (length.round() as i32).clamp(1, whole.max(1));

        (
            (from.round() as i32).clamp(0, (whole - length).max(0)),
            length,
        )
    };
    let (left, width) = along(left, width, whole.width);
    let (top, height) = along(top, height, whole.height);

    Rect::new(left, top, width, height)
}

#[cfg(test)]
mod tests {
    use super::{Sides, Spot, largest_in_shape, moved, sized, sized_in_shape, spot_of};
    use crate::{Rect, Size};

    const WHOLE: Size = Size {
        width: 1000,
        height: 500,
    };
    const FRAME: Rect = Rect::new(100, 100, 200, 100);
    const RIGHT: Sides = Sides {
        left: false,
        top: false,
        right: true,
        bottom: false,
    };
    const CORNER: Sides = Sides {
        left: true,
        top: true,
        right: false,
        bottom: false,
    };

    #[test]
    fn a_frame_is_taken_by_its_edges_its_corners_and_its_middle() {
        let spot = |x, y| spot_of(FRAME, (x, y), 8.0);

        assert_eq!(spot(200.0, 150.0), Spot::Inside);
        assert_eq!(spot(303.0, 150.0), Spot::Edge(RIGHT));
        assert_eq!(spot(95.0, 97.0), Spot::Edge(CORNER));
        assert_eq!(spot(309.0, 150.0), Spot::Outside);
        assert_eq!(CORNER.shape(), "nwse-resize");
        assert_eq!(RIGHT.shape(), "ew-resize");
    }

    #[test]
    fn a_small_frame_can_still_be_moved() {
        let small = Rect::new(10, 10, 12, 12);

        assert_eq!(spot_of(small, (16.0, 16.0), 8.0), Spot::Inside);
    }

    #[test]
    fn a_frame_never_leaves_the_screen_and_is_never_empty() {
        assert_eq!(
            moved(FRAME, (900, -900), WHOLE),
            Rect::new(800, 0, 200, 100)
        );
        assert_eq!(
            sized(FRAME, RIGHT, (900, 50), WHOLE),
            Rect::new(100, 100, 900, 100)
        );
        assert_eq!(
            sized(FRAME, RIGHT, (-300, 0), WHOLE),
            Rect::new(0, 100, 100, 100)
        );
        assert_eq!(
            sized(FRAME, RIGHT, (-200, 0), WHOLE),
            Rect::new(100, 100, 1, 100)
        );
        assert_eq!(
            sized(FRAME, CORNER, (10, 20), WHOLE),
            Rect::new(110, 120, 190, 80)
        );
    }

    #[test]
    fn a_frame_that_keeps_its_shape_grows_from_the_side_across_and_stays_inside() {
        let sized = |sides, by| sized_in_shape(FRAME, sides, by, WHOLE, 2.0);

        assert_eq!(sized(RIGHT, (100, 0)), Rect::new(100, 75, 300, 150));
        assert_eq!(sized(RIGHT, (900, 0)), Rect::new(100, 0, 600, 300));
        assert_eq!(sized(CORNER, (-40, 0)), Rect::new(60, 80, 240, 120));
        assert_eq!(sized(CORNER, (-900, -900)), Rect::new(0, 50, 300, 150));
        assert_eq!(sized(CORNER, (900, 900)).size.width, 1);
    }

    #[test]
    fn a_shape_is_taken_as_large_as_it_fits_near_where_the_frame_was() {
        assert_eq!(
            largest_in_shape(FRAME, WHOLE, 1.0),
            Rect::new(0, 0, 500, 500)
        );
        assert_eq!(
            largest_in_shape(Rect::new(700, 0, 200, 100), WHOLE, 1.0),
            Rect::new(500, 0, 500, 500)
        );
        assert_eq!(
            largest_in_shape(FRAME, WHOLE, 4.0),
            Rect::new(0, 25, 1000, 250)
        );
    }
}
