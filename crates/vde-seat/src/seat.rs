use std::env;

use crate::{
    control::Control,
    error::{Error, Result},
};

const SESSION: &str = "XDG_SESSION_ID";
const SEAT: &str = "XDG_SEAT";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seat {
    pub name: String,
    pub session: String,
}

impl Seat {
    pub fn current() -> Result<Self> {
        Self::told_by(|variable| env::var(variable).ok())
    }

    pub fn controlled(&self) -> Result<Control> {
        Control::of(self)
    }

    fn told_by(ask: impl Fn(&'static str) -> Option<String>) -> Result<Self> {
        let told = |variable| {
            ask(variable)
                .filter(|value| !value.is_empty())
                .ok_or(Error::NoSession { variable })
        };

        Ok(Self {
            name: told(SEAT)?,
            session: told(SESSION)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{SEAT, SESSION, Seat};
    use crate::Error;

    #[test]
    fn a_session_without_a_seat_is_refused() {
        let remote = Seat::told_by(|variable| (variable == SESSION).then(|| "4".to_owned()));

        assert!(matches!(remote, Err(Error::NoSession { variable: SEAT })));
    }
}
