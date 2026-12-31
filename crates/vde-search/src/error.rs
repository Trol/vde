use std::path::PathBuf;

use crate::words;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}", words::cannot_open(path.display()))]
    NothingOpens { path: PathBuf },
    #[error("{}", words::cannot_be_stopped(what))]
    CannotBeStopped { what: String },
    #[error("{}", words::did_not_stop(what))]
    DidNotStop { what: String },
    #[error(transparent)]
    Programs(#[from] vde_programs::Error),
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
