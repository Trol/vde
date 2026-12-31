use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refresh {
    Fixed {
        period: Duration,
    },
    Variable {
        shortest: Duration,
        longest: Duration,
    },
}

impl Refresh {
    pub fn fixed(period: Duration) -> Option<Self> {
        (!period.is_zero()).then_some(Self::Fixed { period })
    }

    pub fn variable(least_hertz: u32, most_hertz: u32) -> Option<Self> {
        if least_hertz >= most_hertz {
            return None;
        }

        Some(Self::Variable {
            shortest: period_of(most_hertz)?,
            longest: period_of(least_hertz)?,
        })
    }

    pub const fn varies(self) -> bool {
        matches!(self, Self::Variable { .. })
    }

    pub const fn shortest(self) -> Duration {
        match self {
            Self::Fixed { period } => period,
            Self::Variable { shortest, .. } => shortest,
        }
    }

    pub fn times_shown(self, between_frames: Duration) -> u32 {
        let Self::Variable { shortest, longest } = self else {
            return 1;
        };

        let needed = between_frames.as_nanos().div_ceil(longest.as_nanos());
        let possible = between_frames.as_nanos() / shortest.as_nanos();

        u32::try_from(needed.min(possible))
            .unwrap_or(u32::MAX)
            .max(1)
    }
}

fn period_of(hertz: u32) -> Option<Duration> {
    Duration::from_secs(1).checked_div(hertz)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::Refresh;

    #[test]
    fn a_film_too_slow_for_the_panel_is_shown_more_than_once_a_frame() {
        let refresh = Refresh::variable(48, 144).unwrap();

        assert_eq!(refresh.times_shown(Duration::from_secs(1) / 100), 1);
        assert_eq!(refresh.times_shown(Duration::from_secs(1) / 24), 2);
        assert_eq!(refresh.times_shown(Duration::from_secs(1) / 10), 5);
    }

    #[test]
    fn a_range_that_is_none_is_no_variable_refresh() {
        assert_eq!(Refresh::variable(60, 60), None);
        assert_eq!(Refresh::variable(0, 60), None);
        assert_eq!(Refresh::fixed(Duration::ZERO), None);
    }
}
