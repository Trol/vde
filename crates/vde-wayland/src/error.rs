use wayland_client::{ConnectError, globals::GlobalError};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no Wayland compositor could be reached")]
    NotReached {
        #[source]
        source: ConnectError,
    },
    #[error("the compositor did not say what it offers")]
    NotAnswered {
        #[source]
        source: GlobalError,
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
