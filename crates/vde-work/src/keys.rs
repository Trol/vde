use std::io;

use serde::{Deserialize, Serialize};
use vde_core::Chord;

use crate::{
    asking::{Asked, answered_by},
    said::{heard, told},
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct ToStrike {
    pub about: String,
    pub keys: Option<Chord>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct WantsKeys {
    pub title: String,
    pub all: Vec<ToStrike>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct GivenKeys {
    pub keys: Vec<Option<Chord>>,
}

impl WantsKeys {
    pub const ASKED_BY: &str = "--keys";

    pub fn put(&self, asked: &Asked) -> io::Result<Option<GivenKeys>> {
        const CONSENT: &str = "vde-consent";

        let mut told = Vec::new();

        self.told(&mut told)?;

        let answer = answered_by(CONSENT, [Self::ASKED_BY.to_owned()], &told, asked)?;

        Ok(answer.and_then(|answer| GivenKeys::heard(answer.as_slice()).ok()))
    }

    pub fn heard(source: impl io::Read) -> io::Result<Self> {
        heard(source)
    }

    pub fn told(&self, to: impl io::Write) -> io::Result<()> {
        told(self, to)
    }
}

impl GivenKeys {
    pub fn heard(source: impl io::Read) -> io::Result<Self> {
        heard(source)
    }

    pub fn told(&self, to: impl io::Write) -> io::Result<()> {
        told(self, to)
    }
}

#[cfg(test)]
mod tests {
    use super::{GivenKeys, ToStrike, WantsKeys};

    #[test]
    fn keys_that_are_wanted_and_given_are_heard_as_they_were_told() {
        let wants = WantsKeys {
            title: "Talk wants keys".to_owned(),
            all: vec![
                ToStrike {
                    about: "Push to talk".to_owned(),
                    keys: "ctrl+shift+f9".parse().ok(),
                },
                ToStrike::default(),
            ],
        };
        let given = GivenKeys {
            keys: vec![None, "super+m".parse().ok()],
        };
        let (mut asked, mut answered) = (Vec::new(), Vec::new());

        wants.told(&mut asked).unwrap();
        given.told(&mut answered).unwrap();

        assert_eq!(WantsKeys::heard(asked.as_slice()).unwrap(), wants);
        assert_eq!(GivenKeys::heard(answered.as_slice()).unwrap(), given);
        assert!(GivenKeys::heard(&[][..]).is_err());
    }
}
