use std::io;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no question was given")]
    NoQuestion,
    #[error("the person could not be asked")]
    NotShown {
        #[source]
        source: io::Error,
    },
    #[error("the answer could not be given")]
    NotSaid {
        #[source]
        source: io::Error,
    },
    #[error("what git tells could not be read")]
    NotHeard {
        #[source]
        source: io::Error,
    },
    #[error("a password that was rejected stays kept")]
    NotForgotten {
        #[source]
        source: vde_secrets_client::Error,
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
