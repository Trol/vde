use std::{io, path::PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("only root can log people in")]
    NotRoot,
    #[error("the account {name}, which draws the login screen, is not here")]
    NoAccountForTheScreen { name: &'static str },
    #[error("where the login screen asks, {}, could not be opened", path.display())]
    Door {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("where this program lies is not known")]
    Unplaced {
        #[source]
        source: io::Error,
    },
    #[error("{program} did not start")]
    NotStarted {
        program: &'static str,
        #[source]
        source: io::Error,
    },
    #[error("a session is open and cannot be waited for")]
    NotAwaited {
        #[source]
        source: io::Error,
    },
    #[error("the login screen ended again and again")]
    ScreenGaveUp,
    #[error(transparent)]
    Password(#[from] vde_password::Error),
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
