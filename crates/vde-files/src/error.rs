use std::io;

use crate::words;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}", words::error_no_home())]
    NoHome,
    #[error("{}", words::error_not_kept())]
    NotKept {
        #[source]
        source: io::Error,
    },
    #[error("{}", words::error_view_not_kept())]
    ViewNotKept {
        #[source]
        source: Box<vde_toolkit::config::Error>,
    },
    #[error("{}", words::error_orders_not_kept())]
    OrdersNotKept {
        #[source]
        source: io::Error,
    },
    #[error(transparent)]
    UsualNotKept { source: vde_programs::Error },
    #[error("{}", words::error_not_asked())]
    NotAsked {
        #[source]
        source: io::Error,
    },
    #[error("{}", words::error_not_answered())]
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
