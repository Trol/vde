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
}

fn period_of(hertz: u32) -> Option<Duration> {
    Duration::from_secs(1).checked_div(hertz)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::Refresh;

    #[test]
    fn a_range_that_is_none_is_no_variable_refresh() {
        assert_eq!(Refresh::variable(60, 60), None);
        assert_eq!(Refresh::variable(0, 60), None);
        assert_eq!(Refresh::fixed(Duration::ZERO), None);
    }
}
