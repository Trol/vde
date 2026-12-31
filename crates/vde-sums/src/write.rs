use crate::{
    natural::Natural,
    number::Number,
    ratio::Ratio,
    units::Unit,
    ways::{DecimalMark, Ways},
};

const SHOWN_DIGITS: u32 = 12;
const KEPT_DIGITS: u32 = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precision {
    Exact,
    Rounded,
    Approximate,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Face {
    Hexadecimal(String),
    Binary(String),
    Octal(String),
    Fraction(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub shown: String,
    pub copied: String,
    pub precision: Precision,
    pub faces: Vec<Face>,
}

struct Decimal {
    is_negative: bool,
    digits: String,
    exponent: i64,
    is_cut: bool,
}

impl Decimal {
    fn new(is_negative: bool, digits: &str, exponent: i64, is_cut: bool) -> Self {
        let digits = digits.trim_end_matches('0');

        Self {
            is_negative: is_negative && !digits.is_empty(),
            digits: digits.to_owned(),
            exponent,
            is_cut,
        }
    }

    fn of_ratio(ratio: &Ratio, places: u32) -> Self {
        if ratio.is_zero() {
            return Self::new(false, "", 0, false);
        }

        let ten = Natural::from(10);
        let least = ten.power(places - 1);
        let guess = ratio.top().written(10).len() as i64 - ratio.bottom().written(10).len() as i64;

        let mut exponent = guess;

        loop {
            let scale = i64::from(places) - 1 - exponent;
            let factor = ten.power(scale.unsigned_abs() as u32);

            let (top, bottom) = if scale >= 0 {
                (ratio.top().times(&factor), ratio.bottom().clone())
            } else {
                (ratio.top().clone(), ratio.bottom().times(&factor))
            };

            let (mut quotient, rest) = top.divided(&bottom);

            if quotient < least {
                exponent -= 1;
                continue;
            }

            if rest.shifted_up(1) >= bottom {
                quotient = quotient.plus(&Natural::from(1));
            }

            let digits = quotient.written(10);
            let carried = digits.len() as i64 - i64::from(places);

            return Self::new(
                ratio.is_negative(),
                &digits,
                exponent + carried,
                !rest.is_zero(),
            );
        }
    }

    fn of_float(number: f64, places: u32) -> Self {
        let written = format!("{:.*e}", places as usize - 1, number.abs());
        let (mantissa, exponent) = written.split_once('e').unwrap_or((&written, "0"));
        let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();

        let exponent = exponent.parse().unwrap_or(0);
        let digits = if number == 0.0 { "" } else { &digits };

        Self::new(number < 0.0, digits, exponent, false)
    }

    fn laid(&self, mark: DecimalMark, is_grouped: bool) -> String {
        const SMALLEST_PLAIN: i64 = -6;
        const LARGEST_PLAIN: i64 = 14;

        if self.digits.is_empty() {
            return "0".to_owned();
        }

        let is_plain = (SMALLEST_PLAIN..=LARGEST_PLAIN).contains(&self.exponent);

        let before_the_mark = if is_plain { self.exponent + 1 } else { 1 };
        let zeros = |count: i64| "0".repeat(usize::try_from(count).unwrap_or(0));

        let digits = format!(
            "{}{}{}",
            zeros(1 - before_the_mark),
            self.digits,
            zeros(before_the_mark - self.digits.len() as i64)
        );
        let (whole, part) = digits.split_at(before_the_mark.max(1) as usize);

        let sign = if self.is_negative { "-" } else { "" };
        let whole = if is_grouped {
            grouped(whole, mark)
        } else {
            whole.to_owned()
        };
        let part = if part.is_empty() {
            String::new()
        } else {
            format!("{}{part}", mark.written())
        };
        let exponent = if is_plain {
            String::new()
        } else {
            format!("e{}", self.exponent)
        };

        format!("{sign}{whole}{part}{exponent}")
    }
}

pub(crate) fn answered(number: &Number, unit: Option<&Unit>, ways: &Ways) -> Answer {
    let mark = ways.decimal_mark;

    let (shown, copied, precision) = match number {
        Number::Exact(ratio) if ratio.is_whole() => whole(ratio, mark),

        Number::Exact(ratio) => {
            let kept = Decimal::of_ratio(ratio, KEPT_DIGITS);
            let (shown, precision) = if kept.is_cut {
                let shown = Decimal::of_ratio(ratio, SHOWN_DIGITS);

                (shown.laid(mark, true), Precision::Rounded)
            } else {
                (kept.laid(mark, true), Precision::Exact)
            };

            (shown, kept.laid(mark, false), precision)
        }

        Number::Near(near) => (
            Decimal::of_float(*near, SHOWN_DIGITS).laid(mark, true),
            Decimal::of_float(*near, KEPT_DIGITS).laid(mark, false),
            Precision::Approximate,
        ),
    };

    let (shown, faces) = match unit {
        Some(unit) if unit.symbol == "°" => (format!("{shown}°"), Vec::new()),
        Some(unit) => (format!("{shown} {}", unit.symbol), Vec::new()),
        None => (shown, faces(number)),
    };

    Answer {
        shown,
        copied,
        precision,
        faces,
    }
}

fn whole(ratio: &Ratio, mark: DecimalMark) -> (String, String, Precision) {
    const MOST_SHOWN_WHOLE: usize = 40;

    let digits = ratio.top().written(10);
    let sign = if ratio.is_negative() { "-" } else { "" };

    let copied = format!("{sign}{digits}");

    if digits.len() <= MOST_SHOWN_WHOLE {
        let shown = format!("{sign}{}", grouped(&digits, mark));

        return (shown, copied, Precision::Exact);
    }

    let short = Decimal::of_ratio(ratio, SHOWN_DIGITS);
    let precision = if short.is_cut {
        Precision::Rounded
    } else {
        Precision::Exact
    };

    (short.laid(mark, true), copied, precision)
}

fn faces(number: &Number) -> Vec<Face> {
    const MOST_FACE_BITS: u64 = 128;
    const MOST_BOTTOM: u128 = 10_000;
    const MOST_TOP: u128 = 1_000_000_000;

    let Number::Exact(ratio) = number else {
        return Vec::new();
    };

    let sign = if ratio.is_negative() { "-" } else { "" };

    if ratio.is_whole() {
        if ratio.bits() > MOST_FACE_BITS {
            return Vec::new();
        }

        let magnitude = ratio.top();

        return vec![
            Face::Hexadecimal(format!(
                "{sign}0x{}",
                magnitude.written(16).to_ascii_uppercase()
            )),
            Face::Binary(format!("{sign}0b{}", magnitude.written(2))),
            Face::Octal(format!("{sign}0o{}", magnitude.written(8))),
        ];
    }

    match (ratio.top().to_u128(), ratio.bottom().to_u128()) {
        (Some(top), Some(bottom)) if top < MOST_TOP && bottom <= MOST_BOTTOM => {
            vec![Face::Fraction(format!("{sign}{top}/{bottom}"))]
        }

        _ => Vec::new(),
    }
}

fn grouped(digits: &str, mark: DecimalMark) -> String {
    const GROUP: usize = 3;

    let mut written = String::with_capacity(digits.len() + digits.len() / GROUP);

    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(GROUP) {
            written.push(mark.between_groups());
        }

        written.push(digit);
    }

    written
}
