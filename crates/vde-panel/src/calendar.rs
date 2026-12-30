use std::rc::Rc;

use jiff::{ToSpan, civil::Date};
use vde_dates::Dates;
use vde_toolkit::{
    Drawn, Element, Leaf,
    widgets::{Icon, Ink, Rect, Sketch},
};

use crate::Message;

pub const NAME: &str = "calendar";

const A_WEEK: usize = 7;
const WEEKS: usize = 6;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Calendar {
    months_from_now: i32,
}

impl Calendar {
    pub fn turn(&mut self, months: i32) {
        const FURTHEST: i32 = 12 * 200;

        self.months_from_now = (self.months_from_now + months).clamp(-FURTHEST, FURTHEST);
    }

    pub fn come_back(&mut self) {
        self.months_from_now = 0;
    }

    pub fn leaf(self, today: Date, dates: Dates) -> Leaf<Message> {
        const WIDE: f32 = 320.0;
        const TALLEST: f32 = 480.0;
        const TALL: f32 = 238.0;

        let first = self.first_of_the_month(today);
        let turn = |icon, months, told: &str| {
            Element::icon(icon, Some(Message::TurnTheCalendar(months))).told(told)
        };
        let named = dates.month(first);
        let head = vec![
            Element::heading(named),
            Element::Spread,
            turn(Icon::Left, -1, "The month before"),
            turn(Icon::Right, 1, "The month after"),
        ];
        let grid = Element::Drawn(Drawn {
            wide: None,
            tall: TALL,
            draw: Rc::new(move |rect, on| draw(rect, on, first, today, &dates)),
        });
        let mut parts = vec![
            Element::title(dates.day(today)),
            Element::Parting,
            Element::row(head),
            grid,
        ];

        if self.months_from_now != 0 {
            parts.push(Element::row(vec![
                Element::Spread,
                Element::button("Today", Message::TurnTheCalendar(-self.months_from_now)),
            ]));
        }

        Leaf {
            view: Element::column(parts),
            wide: WIDE,
            tallest: TALLEST,
        }
    }

    fn first_of_the_month(self, today: Date) -> Date {
        let first = today.first_of_month();

        first
            .checked_add(self.months_from_now.months())
            .unwrap_or(first)
    }
}

fn days_of(first: Date, dates: &Dates) -> impl Iterator<Item = Date> + use<> {
    let before = i64::from(dates.days_since_the_week_began(first));

    (0..(A_WEEK * WEEKS) as i64)
        .filter_map(move |day| first.checked_add((day - before).days()).ok())
}

fn draw(rect: Rect, on: &mut Sketch<'_>, first: Date, today: Date, dates: &Dates) {
    let wear = *on.wear;
    let (wide, tall) = (rect.width / A_WEEK as f32, rect.height / (WEEKS + 1) as f32);
    let cell = |column: usize, row: usize| {
        Rect::new(
            rect.x + column as f32 * wide,
            rect.y + row as f32 * tall,
            wide,
            tall,
        )
    };

    for (column, name) in dates.week().iter().enumerate() {
        on.middle(cell(column, 0), name, Ink::of(wear.dim, wear.floor).small());
    }

    for (at, day) in days_of(first, dates).enumerate() {
        let cell = cell(at % A_WEEK, at / A_WEEK + 1);
        let ink = if day == today {
            let side = cell.width.min(cell.height);
            let round = Rect::new(
                cell.x + (cell.width - side) / 2.0,
                cell.y + (cell.height - side) / 2.0,
                side,
                side,
            );

            on.fill(round, wear.accent, side / 2.0);
            Ink::of(wear.on_accent, wear.accent).bold()
        } else if day.month() == first.month() {
            Ink::of(wear.text, wear.floor)
        } else {
            Ink::of(wear.dim, wear.floor)
        };

        on.middle(cell, &day.day().to_string(), ink);
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use vde_dates::Dates;

    use super::{Calendar, days_of};

    #[test]
    fn a_month_is_shown_in_whole_weeks_from_a_monday() {
        let dates = Dates::default();
        let days: Vec<_> = days_of(date(2026, 3, 1), &dates).collect();

        assert_eq!(days.len(), 42);
        assert_eq!(days[0], date(2026, 2, 23));
        assert_eq!(days[6], date(2026, 3, 1));
        assert_eq!(
            days_of(date(2026, 6, 1), &dates).next(),
            Some(date(2026, 6, 1))
        );
    }

    #[test]
    fn turning_the_calendar_goes_over_the_end_of_a_year() {
        let today = date(2026, 12, 31);
        let mut calendar = Calendar::default();

        calendar.turn(2);
        assert_eq!(calendar.first_of_the_month(today), date(2027, 2, 1));
        calendar.turn(-15);
        assert_eq!(calendar.first_of_the_month(today), date(2025, 11, 1));
        calendar.come_back();
        assert_eq!(calendar.first_of_the_month(today), date(2026, 12, 1));
    }
}
