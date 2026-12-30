pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("unix_chkpwd does not know {name} and said {said}")]
    NotKnown { name: String, said: i32 },
    #[error("the account of {name} has run out, so its password opens nothing")]
    HasExpired { name: String },
    #[error("the lock was closed while the session is locked")]
    Closed,
    #[error(transparent)]
    Password(#[from] vde_password::Error),
    #[error(transparent)]
    Toolkit(#[from] vde_toolkit::Error),
    #[error(transparent)]
    Wayland(#[from] vde_toolkit::wayland::Error),
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
