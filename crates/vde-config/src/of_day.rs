use std::fmt;

use serde::{Deserialize, Serialize};

const HOURS: u16 = 24;
const MINUTES: u16 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(try_from = "Written", into = "String")]
pub struct OfDay(u16);

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("{written} is not a time of day, such as 07:30")]
pub struct NotATime {
    pub written: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Written {
    Hour(u16),
    Clock(String),
}

impl OfDay {
    pub const fn at(hour: u16, minute: u16) -> Self {
        Self((hour % HOURS) * MINUTES + minute % MINUTES)
    }

    pub const fn hour(self) -> u16 {
        self.0 / MINUTES
    }

    pub const fn minute(self) -> u16 {
        self.0 % MINUTES
    }

    #[must_use]
    pub const fn later_by(self, minutes: u16) -> Self {
        Self((self.0 + minutes % (HOURS * MINUTES)) % (HOURS * MINUTES))
    }

    pub const fn is_between(self, from: Self, until: Self) -> bool {
        if from.0 <= until.0 {
            from.0 <= self.0 && self.0 < until.0
        } else {
            from.0 <= self.0 || self.0 < until.0
        }
    }
}

impl fmt::Display for OfDay {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:02}:{:02}", self.hour(), self.minute())
    }
}

impl From<OfDay> for String {
    fn from(time: OfDay) -> Self {
        time.to_string()
    }
}

impl TryFrom<Written> for OfDay {
    type Error = NotATime;

    fn try_from(written: Written) -> Result<Self, NotATime> {
        let written = match written {
            Written::Hour(hour) => return Ok(Self::at(hour, 0)),
            Written::Clock(written) => written,
        };

        written
            .split_once(':')
            .and_then(|(hour, minute)| Some((hour.parse().ok()?, minute.parse().ok()?)))
            .filter(|(hour, minute)| *hour < HOURS && *minute < MINUTES)
            .map(|(hour, minute)| Self::at(hour, minute))
            .ok_or(NotATime { written })
    }
}

#[cfg(test)]
mod tests {
    use super::{NotATime, OfDay, Written};

    #[test]
    fn a_time_is_read_as_a_clock_shows_it_or_as_a_whole_hour() {
        let read = |written: &str| OfDay::try_from(Written::Clock(written.to_owned()));

        assert_eq!(read("07:30"), Ok(OfDay::at(7, 30)));
        assert_eq!(read("7:05"), Ok(OfDay::at(7, 5)));
        assert_eq!(OfDay::try_from(Written::Hour(19)), Ok(OfDay::at(19, 0)));

        for wrong in ["24:00", "12:60", "noon", "7", ""] {
            assert_eq!(
                read(wrong),
                Err(NotATime {
                    written: wrong.to_owned()
                })
            );
        }
    }

    #[test]
    fn a_time_is_written_so_that_it_is_read_again() {
        let time = OfDay::at(7, 5);

        assert_eq!(time.to_string(), "07:05");
        assert_eq!(OfDay::try_from(Written::Clock(time.into())), Ok(time));
    }

    #[test]
    fn a_span_goes_over_midnight_and_a_time_later_begins_anew_there() {
        let (evening, morning) = (OfDay::at(21, 30), OfDay::at(6, 15));

        assert!(evening.is_between(evening, morning));
        assert!(OfDay::at(6, 14).is_between(evening, morning));
        assert!(!morning.is_between(evening, morning));
        assert!(morning.is_between(morning, evening));
        assert!(!evening.is_between(evening, evening));
        assert_eq!(evening.later_by(180), OfDay::at(0, 30));
    }
}
