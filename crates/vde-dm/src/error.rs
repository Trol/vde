pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("only root can log people in")]
    NotRoot,
    #[error("nothing here can check a password yet, so nobody can be logged in")]
    NoAuthenticatorYet,
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
