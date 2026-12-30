use std::{fmt, io};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the supervisor failed while {op}")]
    Supervising {
        op: Op,
        #[source]
        source: io::Error,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    ListeningForSignals,
    LeavingOrphansToOthers,
    Waiting,
}

impl Op {
    pub(crate) fn failed<E: Into<io::Error>>(self) -> impl FnOnce(E) -> Error {
        move |source| Error::Supervising {
            op: self,
            source: source.into(),
        }
    }
}

impl fmt::Display for Op {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::ListeningForSignals => "listening for signals",
            Self::LeavingOrphansToOthers => "leaving what loses its parent to others",
            Self::Waiting => "waiting for its parts",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
