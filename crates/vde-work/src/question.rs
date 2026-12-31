use std::io;

use serde::{Deserialize, Serialize};
use vde_core::Secret;
use zeroize::Zeroizing;

use crate::{
    asking::{Asked, answered_by},
    said::{heard, told},
};

const NOT_REMEMBERED: u8 = 0;
const REMEMBERED: u8 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Asker {
    Ssh,
    Git,
    Sudo,
    Program { name: String, path: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Question {
    Passphrase {
        key: String,
    },
    Password {
        person: String,
        host: String,
    },
    Pin {
        of: String,
    },
    GitName {
        at: String,
    },
    GitPassword {
        at: String,
    },
    Sudo {
        person: Option<String>,
    },
    UnknownHost {
        host: String,
        kind: String,
        fingerprint: String,
    },
    KeyUse {
        key: String,
        fingerprint: String,
    },
    Touch {
        fingerprint: String,
    },
    FromAServer {
        server: String,
        said: String,
    },
    YesOrNo {
        said: String,
    },
    Notice {
        said: String,
    },
    Other {
        said: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Missed {
    Typed,
    Remembered,
    KeyChanged,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct WantsAnAnswer {
    pub asker: Asker,
    pub question: Question,
    pub can_be_remembered: bool,
    pub missed: Option<Missed>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answered {
    pub said: Secret,
    pub is_remembered: bool,
}

impl WantsAnAnswer {
    pub const ASKED_BY: &str = "--answer";

    pub fn put(&self, asked: &Asked) -> io::Result<Option<Answered>> {
        const CONSENT: &str = "vde-consent";

        let mut said = Vec::new();

        self.told(&mut said)?;

        let answer = answered_by(CONSENT, [Self::ASKED_BY.to_owned()], &said, asked)?;

        Ok(answer.and_then(|answer| Answered::heard(&Zeroizing::new(answer))))
    }

    pub fn heard(source: impl io::Read) -> io::Result<Self> {
        heard(source)
    }

    pub fn told(&self, to: impl io::Write) -> io::Result<()> {
        told(self, to)
    }
}

impl Answered {
    pub fn heard(answer: &[u8]) -> Option<Self> {
        let (&flag, said) = answer.split_first()?;
        let is_remembered = match flag {
            NOT_REMEMBERED => false,
            REMEMBERED => true,
            _ => return None,
        };
        let said = Secret::of(std::str::from_utf8(said).ok()?);

        Some(Self {
            said,
            is_remembered,
        })
    }

    pub fn told(&self, mut to: impl io::Write) -> io::Result<()> {
        let flag = if self.is_remembered {
            REMEMBERED
        } else {
            NOT_REMEMBERED
        };

        to.write_all(&[flag])?;
        to.write_all(self.said.reveal().as_bytes())?;
        to.flush()
    }
}

#[cfg(test)]
mod tests {
    use vde_core::Secret;

    use super::{Answered, Asker, Missed, Question, WantsAnAnswer};

    #[test]
    fn a_question_for_a_program_and_its_answer_come_through_a_pipe() {
        let wants = WantsAnAnswer {
            asker: Asker::Ssh,
            question: Question::Passphrase {
                key: "/home/ada/.ssh/id_ed25519".to_owned(),
            },
            can_be_remembered: true,
            missed: Some(Missed::Remembered),
        };
        let answered = Answered {
            said: Secret::of("pass phrase ö"),
            is_remembered: true,
        };
        let (mut asked, mut given) = (Vec::new(), Vec::new());

        wants.told(&mut asked).unwrap();
        answered.told(&mut given).unwrap();

        assert_eq!(WantsAnAnswer::heard(asked.as_slice()).unwrap(), wants);
        assert_eq!(Answered::heard(&given), Some(answered));
    }

    #[test]
    fn silence_is_no_answer_while_an_empty_answer_is_one() {
        assert_eq!(Answered::heard(b""), None);
        assert_eq!(Answered::heard(b"\x07x"), None);
        assert_eq!(Answered::heard(b"\x00"), Some(Answered::default()));
    }
}
