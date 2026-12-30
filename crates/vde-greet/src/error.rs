use std::io;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("what logs people in and its screen no longer hear each other")]
    Broken {
        #[source]
        source: io::Error,
    },
    #[error("a message of {long} bytes is too long to be one")]
    TooLong { long: usize },
    #[error("a message that is none was sent")]
    Garbled {
        #[source]
        source: postcard::Error,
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
