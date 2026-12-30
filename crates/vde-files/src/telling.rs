use jiff::{Timestamp, ZonedDateTime};
use vde_dates::Dates;

pub fn sized(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "kB", "MB", "GB", "TB", "PB"];

    let mut left = bytes as f64;
    let mut unit = 0;

    while left >= 999.5 && unit + 1 < UNITS.len() {
        left /= 1000.0;
        unit += 1;
    }

    if unit > 0 && left < 9.95 {
        format!("{left:.1} {}", UNITS[unit])
    } else {
        format!("{left:.0} {}", UNITS[unit])
    }
}

pub fn counted(items: usize) -> String {
    match items {
        0 => "Empty".to_owned(),
        1 => "1 item".to_owned(),
        items => format!("{items} items"),
    }
}

pub fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);

    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place) % 3 == 0 {
            grouped.push(',');
        }

        grouped.push(digit);
    }

    grouped
}

pub fn dated(second: i64, now: &ZonedDateTime, dates: &Dates) -> String {
    let Ok(then) = Timestamp::from_second(second) else {
        return String::new();
    };
    let then = then.to_zoned_datetime(now.time_zone().clone());
    let (day, time) = (then.date(), dates.time(then.time()));

    if day == now.date() {
        format!("Today, {time}")
    } else if Some(day) == now.date().yesterday().ok() {
        format!("Yesterday, {time}")
    } else {
        format!("{}, {time}", dates.date_in_full(day))
    }
}

pub fn when(second: i64, now: &ZonedDateTime, dates: &Dates) -> String {
    let Ok(then) = Timestamp::from_second(second) else {
        return String::new();
    };
    let then = then.to_zoned_datetime(now.time_zone().clone());
    let (day, time) = (then.date(), dates.time(then.time()));

    if day == now.date() {
        format!("Today, {time}")
    } else if Some(day) == now.date().yesterday().ok() {
        format!("Yesterday, {time}")
    } else if day.year() == now.year() {
        format!("{} {time}", dates.day_and_month_in_short(day))
    } else {
        dates.date_in_short(day)
    }
}

#[cfg(test)]
mod tests {
    use jiff::{civil::date, tz::TimeZone};
    use vde_dates::Dates;

    use super::{dated, grouped, sized, when};

    #[test]
    fn a_size_is_told_with_two_or_three_digits() {
        for (bytes, told) in [
            (0, "0 B"),
            (999, "999 B"),
            (1000, "1.0 kB"),
            (9_960, "10 kB"),
            (999_600, "1.0 MB"),
            (123_456_789, "123 MB"),
            (4_000_000_000_000, "4.0 TB"),
        ] {
            assert_eq!(sized(bytes), told);
        }
    }

    #[test]
    fn a_count_is_told_with_its_thousands_apart() {
        for (number, told) in [
            (7, "7"),
            (999, "999"),
            (1284, "1,284"),
            (12_000_000, "12,000,000"),
        ] {
            assert_eq!(grouped(number), told);
        }
    }

    #[test]
    fn a_day_that_is_not_near_is_told_in_full() {
        let at = |month, day| {
            date(2026, month, day)
                .at(9, 12, 0, 0)
                .to_zoned_datetime(TimeZone::UTC)
                .unwrap()
        };
        let now = at(3, 5);
        let told = |then: jiff::ZonedDateTime| {
            dated(then.timestamp().as_second(), &now, &Dates::default())
        };

        assert_eq!(told(at(3, 5)), "Today, 09:12");
        assert_eq!(told(at(3, 4)), "Yesterday, 09:12");
        assert_eq!(told(at(1, 3)), "3 January 2026, 09:12");
    }

    #[test]
    fn a_time_is_told_as_near_as_it_is() {
        let at = |year, month, day| {
            date(year, month, day)
                .at(14, 3, 0, 0)
                .to_zoned_datetime(TimeZone::UTC)
                .unwrap()
        };
        let now = at(2026, 3, 5);
        let told =
            |then: jiff::ZonedDateTime| when(then.timestamp().as_second(), &now, &Dates::default());

        assert_eq!(told(at(2026, 3, 5)), "Today, 14:03");
        assert_eq!(told(at(2026, 3, 4)), "Yesterday, 14:03");
        assert_eq!(told(at(2026, 1, 9)), "9 Jan 14:03");
        assert_eq!(told(at(2024, 12, 9)), "9 Dec 2024");
    }
}
