mod count;
mod language;
mod numbers;
mod spoken;

extern crate self as vde_words;

pub use crate::{
    count::{Count, Form},
    language::Language,
    numbers::{Money, Numbers, own_names},
    spoken::{chosen, locale_for, numbers, settle, spoken},
};

pub mod common {
    include!(concat!(env!("OUT_DIR"), "/words.rs"));
}

pub fn sized(bytes: u64) -> String {
    const STEP: f64 = 1000.0;
    const UNITS: [fn() -> &'static str; 6] = [
        common::bytes,
        common::kilobytes,
        common::megabytes,
        common::gigabytes,
        common::terabytes,
        common::petabytes,
    ];

    let mut left = bytes as f64;
    let mut unit = 0;

    while left >= 999.5 && unit + 1 < UNITS.len() {
        left /= STEP;
        unit += 1;
    }

    let places = usize::from(unit > 0 && left < 9.95);

    format!("{} {}", numbers().decimal(left, places), UNITS[unit]())
}

pub fn mid_sentence(name: &str) -> String {
    if spoken() == Language::German {
        name.to_owned()
    } else {
        name.to_lowercase()
    }
}

#[macro_export]
macro_rules! catalogue {
    () => {
        include!(concat!(env!("OUT_DIR"), "/words.rs"));
    };
}

#[cfg(test)]
mod tests {
    use crate::{Language, mid_sentence, settle, sized};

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
    fn a_size_has_the_decimal_mark_of_the_language() {
        settle(Some(Language::German));

        assert_eq!(sized(1500), "1,5 kB");
    }

    #[test]
    fn a_name_within_a_sentence_keeps_the_large_letters_of_german() {
        assert_eq!(mid_sentence("Night light"), "night light");

        settle(Some(Language::German));

        assert_eq!(mid_sentence("Nachtlicht"), "Nachtlicht");
    }
}
