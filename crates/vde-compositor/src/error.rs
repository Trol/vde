pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("standard input is no listening socket; vde-session starts the compositor with one")]
    NoSocket,
    #[error("the compositor cannot show anything yet")]
    NothingShownYet,
    #[error("this machine cannot run VDE: {failed} of the checks failed")]
    CannotRunHere { failed: usize },
    #[error(transparent)]
    Seat(#[from] vde_seat::Error),
    #[error(transparent)]
    Kms(#[from] vde_kms::Error),
    #[error(transparent)]
    Render(#[from] vde_render::Error),
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
