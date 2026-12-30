use std::{io, path::PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("there is no folder where PipeWire would be, as XDG_RUNTIME_DIR is not set")]
    NoFolder,
    #[error("PipeWire is not reached at {}", at.display())]
    NotReached {
        at: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("the connection to PipeWire is lost")]
    Lost {
        #[source]
        source: io::Error,
    },
    #[error("PipeWire hung up")]
    HungUp,
    #[error("PipeWire said something that has no sense")]
    NotUnderstood,
    #[error("PipeWire refuses: {why}")]
    Refused { why: String },
    #[error("memory shared with PipeWire is not reached")]
    NoMemory {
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
