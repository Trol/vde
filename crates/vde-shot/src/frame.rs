use vde_core::{Point, Rect, Size};

use crate::marks::At;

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

pub fn spot_of(frame: Rect, at: At, reach: f32) -> Spot {
    let (left, top) = (frame.origin.x as f32, frame.origin.y as f32);
    let (right, bottom) = (frame.right() as f32, frame.bottom() as f32);

    let is_beside = (left - reach..=right + reach).contains(&at.x)
        && (top - reach..=bottom + reach).contains(&at.y);

    if !is_beside {
        return Spot::Outside;
    }

    let within = |at: f32, from: f32, to: f32| (from..to).contains(&at);
    let inwards = |length: f32| reach.min(length / 4.0);
    let (across, down) = (inwards(right - left), inwards(bottom - top));

    let sides = Sides {
        left: at.x < left + across,
        top: at.y < top + down,
        right: at.x > right - across,
        bottom: at.y > bottom - down,
    };

    if sides != Sides::default() {
        Spot::Edge(sides)
    } else if within(at.x, left, right) && within(at.y, top, bottom) {
        Spot::Inside
    } else {
        Spot::Outside
    }
}

pub fn moved(frame: Rect, (across, down): (i32, i32), whole: Size) -> Rect {
    let within = |at: i32, length: i32, whole: i32| at.clamp(0, (whole - length).max(0));

    Rect {
        origin: Point {
            x: within(frame.origin.x + across, frame.size.width, whole.width),
            y: within(frame.origin.y + down, frame.size.height, whole.height),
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

pub fn sized_freely((from, to): (At, At), sides: Sides, (across, down): (f32, f32)) -> [At; 2] {
    let by = |is_held: bool, by: f32| if is_held { by } else { 0.0 };

    [
        from.moved(by(sides.left, across), by(sides.top, down)),
        to.moved(by(sides.right, across), by(sides.bottom, down)),
    ]
}

#[cfg(test)]
mod tests {
    use vde_core::{Rect, Size};

    use super::{Sides, Spot, moved, sized, spot_of};
    use crate::marks::At;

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
        let spot = |x, y| spot_of(FRAME, At::new(x, y), 8.0);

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

        assert_eq!(spot_of(small, At::new(16.0, 16.0), 8.0), Spot::Inside);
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
}
