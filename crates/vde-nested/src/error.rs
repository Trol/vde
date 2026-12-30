use std::io;

use wayland_client::{
    ConnectError, DispatchError,
    backend::WaylandError,
    globals::{BindError, GlobalError},
};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("there is no Wayland desktop to open a window on")]
    NoDesktop {
        #[source]
        source: ConnectError,
    },
    #[error("the desktop did not say what it offers")]
    NoOffers {
        #[source]
        source: GlobalError,
    },
    #[error("the desktop does not offer {name}")]
    Lacks {
        name: &'static str,
        #[source]
        source: BindError,
    },
    #[error("the desktop is no longer heard")]
    Unheard {
        #[source]
        source: Box<DispatchError>,
    },
    #[error("the desktop no longer listens")]
    Unsent {
        #[source]
        source: Box<WaylandError>,
    },
    #[error("could not wait for what the desktop says")]
    Waiting {
        #[source]
        source: io::Error,
    },
    #[error("the desktop did not say which graphics card it draws with")]
    NoGraphicsCard,
    #[error("the windows are open already")]
    OpenAlready,
    #[error("no windows are open")]
    NothingOpen,
    #[error("`{said}` is no size of a window, as 1280x800 is")]
    NoSize { said: String },
    #[error("`{said}` is no number of windows")]
    NoCount { said: String },
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
