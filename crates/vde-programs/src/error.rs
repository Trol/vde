use std::{io, path::PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{name} does not say how it is started")]
    NothingToStart { name: String },
    #[error("{name} runs in a terminal, and none was found")]
    NoTerminal { name: String },
    #[error("no terminal was found")]
    NoTerminalFound,
    #[error("{name} could not be started: {source}")]
    NotStarted {
        name: String,
        #[source]
        source: io::Error,
    },
    #[error("neither XDG_CONFIG_HOME nor HOME says where settings are kept")]
    NoFolderForSettings,
    #[error("{} could not be written: {source}", path.display())]
    NotKept {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
