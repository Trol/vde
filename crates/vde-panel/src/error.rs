use std::{io, path::PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("there is no clock to wake the panel")]
    NoClock {
        #[source]
        source: io::Error,
    },
    #[error("no program opens {}", path.display())]
    NothingOpens { path: PathBuf },
    #[error(transparent)]
    Programs(#[from] vde_programs::Error),
    #[error(transparent)]
    Toolkit(#[from] vde_toolkit::Error),
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
