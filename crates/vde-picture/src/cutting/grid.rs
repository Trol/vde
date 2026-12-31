use vde_core::{Rect, Size};

use crate::turn::{Side, Turn};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    block: Size,
    turn: Turn,
}

#[derive(Clone, Copy, Debug)]
struct Lines {
    every: i32,
    are_from_the_end: bool,
}

impl Grid {
    pub(crate) const fn new(block: Size, turn: Turn) -> Self {
        Self { block, turn }
    }

    pub(crate) const fn parts(self) -> (Size, Turn) {
        (self.block, self.turn)
    }

    #[must_use]
    pub fn turned(self, side: Side) -> Self {
        Self {
            turn: self.turn.then(side),
            ..self
        }
    }

    pub fn steps(self) -> (i32, i32) {
        let (across, down) = self.lines();

        (across.every, down.every)
    }

    pub fn steps_of_the_far_edges(self) -> (i32, i32) {
        let far = |lines: Lines| {
            if lines.are_from_the_end {
                lines.every
            } else {
                1
            }
        };
        let (across, down) = self.lines();

        (far(across), far(down))
    }

    #[must_use]
    pub fn grown(self, frame: Rect, whole: Size) -> Rect {
        self.along_both(frame, whole, Lines::grown)
    }

    #[must_use]
    pub fn shifted(self, frame: Rect, whole: Size) -> Rect {
        self.along_both(frame, whole, |lines, from, to, length| {
            let (start, end) = lines.grown(from, to, length);

            let by = (start - from) + (end - to);

            (from + by, to + by)
        })
    }

    #[must_use]
    pub fn nearest(self, frame: Rect, whole: Size) -> Rect {
        self.along_both(frame, whole, Lines::nearest)
    }

    pub(crate) fn takes(self, frame: Rect, whole: Size) -> bool {
        self.grown(frame, whole) == frame
    }

    fn lines(self) -> (Lines, Lines) {
        let Size { width, height } = self.block;
        let (across_is_mirrored, down_is_mirrored) = self.turn.mirrors();
        let lines = |every, are_from_the_end| Lines {
            every,
            are_from_the_end,
        };

        if self.turn.swaps_sides {
            (
                lines(height, down_is_mirrored),
                lines(width, across_is_mirrored),
            )
        } else {
            (
                lines(width, across_is_mirrored),
                lines(height, down_is_mirrored),
            )
        }
    }

    fn along_both(
        self,
        frame: Rect,
        whole: Size,
        moved: impl Fn(Lines, i32, i32, i32) -> (i32, i32),
    ) -> Rect {
        let (across, down) = self.lines();
        let (left, right) = moved(across, frame.origin.x, frame.right(), whole.width);
        let (top, bottom) = moved(down, frame.origin.y, frame.bottom(), whole.height);

        Rect::new(left, top, right - left, bottom - top)
    }
}

impl Lines {
    fn grown(self, from: i32, to: i32, length: i32) -> (i32, i32) {
        if self.are_from_the_end {
            (from, length - (length - to) / self.every * self.every)
        } else {
            (from - from % self.every, to)
        }
    }

    fn nearest(self, from: i32, to: i32, length: i32) -> (i32, i32) {
        let room = length - (to - from);
        let wished = if self.are_from_the_end {
            length - to
        } else {
            from
        };

        let away = ((wished + self.every / 2) / self.every).min(room / self.every) * self.every;
        let start = if self.are_from_the_end {
            room - away
        } else {
            away
        };

        (start, start + to - from)
    }
}

#[cfg(test)]
mod tests {
    use vde_core::{Rect, Size};

    use super::Grid;
    use crate::turn::{Side, Turn};

    const BLOCK: Size = Size {
        width: 16,
        height: 8,
    };
    const WHOLE: Size = Size {
        width: 100,
        height: 60,
    };

    #[test]
    fn a_frame_moves_to_the_lines_of_the_side_the_picture_begins_on() {
        let grid = Grid::new(BLOCK, Turn::default());
        let frame = Rect::new(21, 13, 40, 30);

        assert_eq!(grid.grown(frame, WHOLE), Rect::new(16, 8, 45, 35));
        assert_eq!(grid.shifted(frame, WHOLE), Rect::new(16, 8, 40, 30));
        assert_eq!(grid.nearest(frame, WHOLE), Rect::new(16, 16, 40, 30));
        assert_eq!(
            grid.nearest(Rect::new(59, 29, 40, 30), WHOLE),
            Rect::new(48, 24, 40, 30)
        );
        assert!(grid.takes(Rect::new(32, 8, 3, 3), WHOLE));
        assert!(!grid.takes(frame, WHOLE));
        assert_eq!(grid.steps(), (16, 8));
        assert_eq!(grid.steps_of_the_far_edges(), (1, 1));
    }

    #[test]
    fn a_turned_picture_has_its_lines_at_the_other_edges() {
        let grid = Grid::new(BLOCK, Turn::default()).turned(Side::Right);
        let frame = Rect::new(13, 21, 30, 40);
        let whole = Size {
            width: 60,
            height: 100,
        };

        assert_eq!(grid.steps(), (8, 16));
        assert_eq!(grid.steps_of_the_far_edges(), (8, 1));
        assert_eq!(grid.grown(frame, whole), Rect::new(13, 16, 31, 45));
        assert_eq!(grid.shifted(frame, whole), Rect::new(14, 16, 30, 40));
        assert_eq!(grid.turned(Side::Left), Grid::new(BLOCK, Turn::default()));
    }

    #[test]
    fn a_frame_on_the_lines_stays_inside_and_takes_whole_blocks() {
        for orientation in 1..=8 {
            let turn = Turn::of(orientation);
            let whole = turn.size_of(WHOLE);
            let grid = Grid::new(BLOCK, turn);

            for (x, y, width, height) in [(0, 0, 100, 60), (1, 1, 1, 1), (37, 11, 23, 41)] {
                let frame = Rect::new(
                    x,
                    y,
                    width.min(whole.width - x),
                    height.min(whole.height - y),
                );

                for moved in [
                    grid.grown(frame, whole),
                    grid.shifted(frame, whole),
                    grid.nearest(frame, whole),
                ] {
                    let stored = turn.stored(moved, WHOLE);

                    assert!(moved.origin.x >= 0 && moved.right() <= whole.width);
                    assert!(moved.origin.y >= 0 && moved.bottom() <= whole.height);
                    assert!(
                        grid.takes(moved, whole),
                        "{orientation} {frame:?} {moved:?}"
                    );
                    assert_eq!(
                        (stored.origin.x % 16, stored.origin.y % 8),
                        (0, 0),
                        "{orientation} {frame:?} {moved:?}"
                    );
                }

                assert_eq!(grid.grown(frame, whole).shared_with(&frame), Some(frame));
            }
        }
    }
}
