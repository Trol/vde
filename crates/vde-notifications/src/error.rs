pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("notifications could not be offered on the session bus")]
    NotOffered {
        #[source]
        source: Box<zbus::Error>,
    },
    #[error("the compositor is gone")]
    CompositorGone,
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
