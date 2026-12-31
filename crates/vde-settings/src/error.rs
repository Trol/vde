use std::{io, process::ExitStatus};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Config(#[from] vde_config::Error),
    #[error("the picker was not started: {source}")]
    PickerNotStarted {
        #[source]
        source: io::Error,
    },
    #[error("nothing was heard from the picker: {source}")]
    PickerNotHeard {
        #[source]
        source: io::Error,
    },
    #[error("the picker ended with {status}")]
    PickerFailed { status: ExitStatus },
    #[error("the settings are not listed: {source}")]
    NotListed {
        #[source]
        source: io::Error,
    },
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
