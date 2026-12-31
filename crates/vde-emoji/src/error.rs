use std::{io, path::PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("could not read {}", path.display())]
    Unread {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("line {line} of {} cannot be read", path.display())]
    Damaged { path: PathBuf, line: usize },
    #[error("could not write {}", path.display())]
    NotKept {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("there is no folder to keep what was used in")]
    NoStateFolder,
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
