use vde_core::{Point, Rect, Size};

struct Grid {
    beside: usize,
    cell: Size,
}

pub fn spread(windows: &[Rect], within: Rect, gap: Size) -> Vec<Rect> {
    let Some(grid) = best_for(windows, within, gap) else {
        return Vec::new();
    };
    let mut order: Vec<usize> = (0..windows.len()).collect();
    let middle = |place: &usize| {
        let Rect { origin, size } = windows[*place];

        (origin.x + size.width / 2, origin.y + size.height / 2)
    };
    let rows = windows.len().div_ceil(grid.beside) as i32;

    let whole = rows * grid.cell.height + (rows - 1) * gap.height;
    let mut put = vec![Rect::default(); windows.len()];

    order.sort_by_key(|place| middle(place).1);

    for (row, at) in order.chunks_mut(grid.beside).zip(0..) {
        row.sort_by_key(|place| middle(place).0);

        let sizes: Vec<Size> = row
            .iter()
            .map(|place| fitted(windows[*place].size, grid.cell))
            .collect();
        let wide: i32 =
            sizes.iter().map(|size| size.width).sum::<i32>() + gap.width * (sizes.len() as i32 - 1);
        let top = within.origin.y
            + (within.size.height - whole) / 2
            + at * (grid.cell.height + gap.height);
        let mut left = within.origin.x + (within.size.width - wide) / 2;

        for (place, size) in row.iter().zip(sizes) {
            put[*place] = Rect {
                origin: Point {
                    x: left,
                    y: top + (grid.cell.height - size.height) / 2,
                },
                size,
            };
            left += size.width + gap.width;
        }
    }

    put
}

fn best_for(windows: &[Rect], within: Rect, gap: Size) -> Option<Grid> {
    let count = windows.len();
    let seen = |grid: &Grid| {
        windows
            .iter()
            .map(|window| {
                let Size { width, height } = fitted(window.size, grid.cell);

                i64::from(width) * i64::from(height)
            })
            .sum::<i64>()
    };

    (1..=count)
        .rev()
        .map(|rows| {
            let beside = count.div_ceil(rows);
            let length = |whole: i32, parts: usize, gap: i32| {
                let parts = parts as i32;

                ((whole - gap * (parts - 1)) / parts).max(1)
            };

            Grid {
                beside,
                cell: Size {
                    width: length(within.size.width, beside, gap.width),
                    height: length(within.size.height, count.div_ceil(beside), gap.height),
                },
            }
        })
        .max_by_key(seen)
}

fn fitted(size: Size, cell: Size) -> Size {
    let share = |cell: i32, length: i32| f64::from(cell) / f64::from(length.max(1));
    let share = share(cell.width, size.width)
        .min(share(cell.height, size.height))
        .min(1.0);
    let length = |length: i32| ((f64::from(length) * share) as i32).max(1);

    Size {
        width: length(size.width),
        height: length(size.height),
    }
}

#[cfg(test)]
mod tests {
    use vde_core::{Rect, Size};

    use super::spread;

    const SCREEN: Rect = Rect::new(100, 50, 1600, 900);
    const GAP: Size = Size {
        width: 20,
        height: 60,
    };

    #[test]
    fn windows_never_lie_over_each_other_or_leave_the_screen() {
        for count in 0..24 {
            let windows: Vec<Rect> = (0..count)
                .map(|at| Rect::new(at * 40, at * 25, 300 + at * 90, 1000 - at * 30))
                .collect();
            let put = spread(&windows, SCREEN, GAP);

            assert_eq!(put.len(), windows.len());

            for (at, area) in put.iter().enumerate() {
                assert!(area.origin.x >= SCREEN.origin.x && area.right() <= SCREEN.right());
                assert!(area.origin.y >= SCREEN.origin.y && area.bottom() <= SCREEN.bottom());
                assert!(put[..at].iter().all(|other| !other.meets(area)), "{put:?}");
            }
        }
    }

    #[test]
    fn a_window_keeps_its_shape_and_is_never_made_larger() {
        let small = Rect::new(0, 0, 200, 100);
        let wide = Rect::new(0, 0, 3000, 1000);

        assert_eq!(spread(&[small], SCREEN, GAP)[0].size, small.size);
        assert_eq!(
            spread(&[wide], SCREEN, GAP),
            [Rect::new(100, 50 + (900 - 533) / 2, 1600, 533)]
        );
    }

    #[test]
    fn what_was_on_the_left_stays_on_the_left() {
        let right = Rect::new(900, 100, 600, 600);
        let left = Rect::new(0, 100, 600, 600);

        let put = spread(&[right, left], SCREEN, GAP);

        assert!(put[1].right() < put[0].origin.x);
        assert_eq!(put[0].origin.y, put[1].origin.y);
    }
}
