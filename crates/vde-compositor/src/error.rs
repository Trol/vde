use std::io;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("standard input is no listening socket; vde-session starts the compositor with one")]
    NoSocket,
    #[error("no graphics card of this seat has a screen to show anything on")]
    NoScreen,
    #[error("a screen without a refresh cannot be shown anything on")]
    NoRefresh,
    #[error("the Wayland display could not be made")]
    NoDisplay {
        #[source]
        source: wayland_server::backend::InitError,
    },
    #[error("the keymap could not be laid out for programs")]
    Keymap {
        #[source]
        source: io::Error,
    },
    #[error("the formats of pictures could not be laid out for programs")]
    Formats {
        #[source]
        source: io::Error,
    },
    #[error("the programs could not be heard")]
    Clients {
        #[source]
        source: io::Error,
    },
    #[error("could not wait for what happens next")]
    Waiting {
        #[source]
        source: io::Error,
    },
    #[error("this machine cannot run VDE: {failed} of the checks failed")]
    CannotRunHere { failed: usize },
    #[error(transparent)]
    Seat(#[from] vde_seat::Error),
    #[error(transparent)]
    Kms(#[from] vde_kms::Error),
    #[error(transparent)]
    Input(#[from] vde_input::Error),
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
