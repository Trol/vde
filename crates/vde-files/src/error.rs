use std::io;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no folder was named, and HOME does not name one")]
    NoHome,
    #[error("the favourites could not be kept")]
    NotKept {
        #[source]
        source: io::Error,
    },
    #[error("how files are shown could not be remembered")]
    ViewNotKept {
        #[source]
        source: Box<vde_toolkit::config::Error>,
    },
    #[error("the order of this folder could not be remembered")]
    OrdersNotKept {
        #[source]
        source: io::Error,
    },
    #[error("what is to be chosen was not understood")]
    NotAsked {
        #[source]
        source: io::Error,
    },
    #[error("what was chosen could not be told")]
    NotAnswered {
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
