use vde_toolkit::widgets::{Measure, Rect};

pub const FROM_THE_EDGE: f32 = 12.0;
pub const TAG: f32 = 24.0;
pub const TAG_AWAY: f32 = 8.0;

const BESIDE_THE_PART: f32 = 12.0;
const BESIDE_THE_MARK: f32 = 10.0;

pub fn of_the_bar(
    part: Rect,
    screen: Rect,
    (width, height): (f32, f32),
    kept_free: f32,
    measure: &Measure,
) -> (f32, f32) {
    let away = measure.of(BESIDE_THE_PART);
    let tag = measure.of(TAG + TAG_AWAY);
    let left = within(
        part.x + (part.width - width) / 2.0,
        (screen.x, screen.right()),
        width,
        away,
    );
    let below = part.bottom() + away;

    let above = part.y - tag - away - height;

    let top = if below + height + kept_free + away <= screen.bottom() {
        below
    } else if above - kept_free >= screen.y + away {
        above
    } else {
        part.bottom().min(screen.bottom()) - away - height
    };

    (left, top)
}

pub fn of_the_options(
    mark: Rect,
    bar: Rect,
    screen: Rect,
    (width, height): (f32, f32),
    measure: &Measure,
) -> (f32, f32) {
    let away = measure.of(BESIDE_THE_MARK);
    let edge = measure.of(FROM_THE_EDGE);
    let across = within(
        mark.x + (mark.width - width) / 2.0,
        (screen.x, screen.right()),
        width,
        edge,
    );
    let down = within(
        mark.y + (mark.height - height) / 2.0,
        (screen.y, screen.bottom()),
        height,
        edge,
    );
    let fits = |&(left, top): &(f32, f32)| {
        let card = Rect::new(left, top, width, height);

        left >= screen.x + edge
            && top >= screen.y + edge
            && card.right() <= screen.right() - edge
            && card.bottom() <= screen.bottom() - edge
            && !meet(card, bar)
            && !meet(card, mark)
    };

    [
        (across, mark.bottom() + away),
        (across, mark.y - away - height),
        (mark.x - away - width, down),
        (mark.right() + away, down),
        (across, bar.y - away - height),
        (across, bar.bottom() + away),
    ]
    .into_iter()
    .find(fits)
    .unwrap_or((across, screen.y + edge))
}

pub fn of_the_options_at_the_bar(
    bar: Rect,
    part: Rect,
    screen: Rect,
    (width, height): (f32, f32),
    measure: &Measure,
) -> (f32, f32) {
    let away = measure.of(BESIDE_THE_MARK);
    let edge = measure.of(FROM_THE_EDGE);
    let left = within(
        bar.x + (bar.width - width) / 2.0,
        (screen.x, screen.right()),
        width,
        edge,
    );
    let below = bar.bottom() + away;
    let above = bar.y - away - height;

    let has_room_below = below + height + edge <= screen.bottom();
    let has_room_above = above >= screen.y + edge;

    let top = if has_room_below && (bar.y >= part.bottom() || !has_room_above) {
        below
    } else {
        above
    };

    (left, top)
}

pub fn of_the_loupe(
    (x, y): (f32, f32),
    screen: Rect,
    (width, height): (f32, f32),
    measure: &Measure,
) -> (f32, f32) {
    const BESIDE_THE_POINTER: f32 = 20.0;

    let away = measure.of(BESIDE_THE_POINTER);
    let beside = |at: f32, length: f32, end: f32| {
        if at + away + length <= end {
            at + away
        } else {
            at - away - length
        }
    };

    (
        beside(x, width, screen.right()).round(),
        beside(y, height, screen.bottom()).round(),
    )
}

fn within(at: f32, (start, end): (f32, f32), length: f32, edge: f32) -> f32 {
    at.clamp(start + edge, (end - edge - length).max(start + edge))
        .round()
}

fn meet(one: Rect, other: Rect) -> bool {
    let shared = one.shared_with(&other);

    shared.width > 0.0 && shared.height > 0.0
}

#[cfg(test)]
mod tests {
    use vde_toolkit::widgets::{Measure, Rect};

    use super::{meet, of_the_bar, of_the_loupe, of_the_options, of_the_options_at_the_bar};

    const SCREEN: Rect = Rect::new(0.0, 0.0, 1000.0, 600.0);

    fn measure() -> Measure {
        Measure::like(1.0, 8.0, 17.0)
    }

    #[test]
    fn the_bar_lies_below_above_or_within_what_is_chosen_and_never_off_the_screen() {
        let at = |x, y, width, height| {
            of_the_bar(
                Rect::new(x, y, width, height),
                SCREEN,
                (400.0, 48.0),
                54.0,
                &measure(),
            )
        };

        assert_eq!(at(300.0, 100.0, 400.0, 200.0), (300.0, 312.0));
        assert_eq!(at(300.0, 300.0, 400.0, 290.0), (300.0, 208.0));
        assert_eq!(at(0.0, 0.0, 1000.0, 600.0), (300.0, 540.0));
        assert_eq!(at(0.0, 100.0, 50.0, 50.0), (12.0, 162.0));
        assert_eq!(at(990.0, 100.0, 10.0, 10.0), (588.0, 122.0));
    }

    #[test]
    fn what_can_be_done_with_a_mark_never_covers_it_or_the_bar_and_stays_on_the_screen() {
        let bar = Rect::new(250.0, 450.0, 500.0, 48.0);
        let size = (300.0, 44.0);

        let at = |mark: Rect| {
            let (x, y) = of_the_options(mark, bar, SCREEN, size, &measure());

            let card = Rect::new(x, y, size.0, size.1);

            assert!(!meet(card, bar), "{mark:?}");
            assert!(!meet(card, mark), "{mark:?}");
            assert!(x >= 0.0 && y >= 0.0, "{mark:?}");
            assert!(card.right() <= 1000.0 && card.bottom() <= 600.0, "{mark:?}");

            (x, y)
        };

        assert_eq!(at(Rect::new(400.0, 100.0, 200.0, 80.0)), (350.0, 190.0));
        assert_eq!(at(Rect::new(400.0, 320.0, 200.0, 120.0)), (350.0, 266.0));
        assert_eq!(at(Rect::new(500.0, 20.0, 100.0, 400.0)), (190.0, 198.0));
        assert_eq!(at(Rect::new(0.0, 0.0, 60.0, 40.0)), (12.0, 50.0));

        at(Rect::new(960.0, 560.0, 40.0, 40.0));
        at(Rect::new(0.0, 300.0, 1000.0, 100.0));
    }

    #[test]
    fn with_nothing_chosen_the_choices_hang_at_the_bar_on_the_side_away_from_the_part() {
        let part = Rect::new(200.0, 100.0, 600.0, 200.0);
        let at = |bar| of_the_options_at_the_bar(bar, part, SCREEN, (300.0, 44.0), &measure());

        assert_eq!(at(Rect::new(250.0, 312.0, 500.0, 48.0)), (350.0, 370.0));
        assert_eq!(at(Rect::new(250.0, 540.0, 500.0, 48.0)), (350.0, 486.0));
        assert_eq!(at(Rect::new(250.0, 40.0, 500.0, 48.0)), (350.0, 98.0));
    }

    #[test]
    fn the_glass_is_beside_the_pointer_and_turns_to_the_other_side_at_the_edges() {
        let at = |x, y| of_the_loupe((x, y), SCREEN, (138.0, 168.0), &measure());

        assert_eq!(at(100.0, 100.0), (120.0, 120.0));
        assert_eq!(at(990.0, 100.0), (832.0, 120.0));
        assert_eq!(at(100.0, 590.0), (120.0, 402.0));
        assert_eq!(at(999.0, 599.0), (841.0, 411.0));
    }
}
