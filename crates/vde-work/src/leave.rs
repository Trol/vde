use std::{io, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    asking::{Asked, answered_by},
    choosing::Ask,
    said::{heard, told},
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Leave {
    pub title: String,
    pub about: String,
    pub more: String,
    pub picture: Option<PathBuf>,
    pub grants: String,
    pub denies: String,
    pub also: String,
    pub asks: Vec<Ask>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Granted {
    pub answers: Vec<(String, String)>,
}

impl Leave {
    pub const ASKED_BY: &str = "--ask";

    pub fn put(&self, asked: &Asked) -> io::Result<Option<Granted>> {
        const CONSENT: &str = "vde-consent";

        let mut told = Vec::new();

        self.told(&mut told)?;

        let answer = answered_by(CONSENT, [Self::ASKED_BY.to_owned()], &told, asked)?;

        Ok(answer.and_then(|answer| Granted::heard(answer.as_slice()).ok()))
    }

    pub fn heard(source: impl io::Read) -> io::Result<Self> {
        heard(source)
    }

    pub fn told(&self, to: impl io::Write) -> io::Result<()> {
        told(self, to)
    }
}

impl Granted {
    const OTHERWISE: &str = "otherwise";

    pub fn otherwise() -> Self {
        Self {
            answers: vec![(Self::OTHERWISE.to_owned(), Ask::YES.to_owned())],
        }
    }

    pub fn is_otherwise(&self) -> bool {
        *self == Self::otherwise()
    }

    pub fn to(asks: &[Ask]) -> Self {
        Self {
            answers: asks
                .iter()
                .map(|ask| (ask.id.clone(), ask.answer.clone()))
                .collect(),
        }
    }

    pub fn heard(source: impl io::Read) -> io::Result<Self> {
        heard(source)
    }

    pub fn told(&self, to: impl io::Write) -> io::Result<()> {
        told(self, to)
    }
}

#[cfg(test)]
mod tests {
    use super::{Granted, Leave};

    #[test]
    fn leave_is_given_only_by_an_answer_even_one_that_says_nothing_more() {
        let leave = Leave {
            title: "May it look?".to_owned(),
            ..Leave::default()
        };
        let (mut asked, mut answered) = (Vec::new(), Vec::new());

        leave.told(&mut asked).unwrap();
        Granted::to(&leave.asks).told(&mut answered).unwrap();

        assert_eq!(Leave::heard(asked.as_slice()).unwrap(), leave);
        assert_eq!(
            Granted::heard(answered.as_slice()).unwrap(),
            Granted::default()
        );
        assert!(Granted::heard(&[][..]).is_err());
    }
}
