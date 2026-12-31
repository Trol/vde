pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the keyring cannot be reached")]
    NotThere {
        #[source]
        source: Box<zbus::Error>,
    },
    #[error("the keyring refused")]
    Refused {
        #[source]
        source: Box<zbus::Error>,
    },
    #[error("the keyring stayed closed")]
    Dismissed,
    #[error("what the keyring answered was not understood")]
    Garbled,
    #[error("the line to the keyring could not be sealed")]
    NotSealed {
        #[source]
        source: vde_vault::Error,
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
