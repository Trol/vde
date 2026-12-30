use std::fmt;

use zeroize::Zeroizing;

#[derive(Clone)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(typed: String) -> Self {
        Self(Zeroizing::new(typed))
    }

    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret")
    }
}

#[derive(Clone, Debug)]
pub enum Request {
    Begin { user: String },
    Answer(Secret),
    Start { session: String },
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Ask { prompt: String, is_hidden: bool },
    Granted,
    Refused,
    Starting,
    Cancelled,
    OutOfTurn,
}

#[cfg(test)]
mod tests {
    use super::{Request, Secret};

    #[test]
    fn a_secret_is_never_written_out() {
        let request = Request::Answer(Secret::new("hunter2".to_owned()));

        assert!(!format!("{request:?}").contains("hunter2"));
    }
}
