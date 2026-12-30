use std::{io, path::PathBuf, process::ExitStatus};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("there is no {said} to take a picture of")]
    UnknownWish { said: String },
    #[error("no screen could be taken a picture of")]
    NothingTaken,
    #[error("nothing was chosen")]
    NothingChosen,
    #[error("no folder is there to keep it in")]
    NoHome,
    #[error("the picture could not be kept as {}", path.display())]
    NotKept {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("the picture could not be copied")]
    NotCopied {
        #[source]
        source: io::Error,
    },
    #[error("the clipboard could not keep the picture: {status}")]
    NotHeld { status: ExitStatus },
    #[error("no picture was named to edit")]
    NoFileNamed,
    #[error("no name for the file could be asked for")]
    NotAsked {
        #[source]
        source: io::Error,
    },
    #[error(transparent)]
    Picture(#[from] vde_picture::Error),
    #[error(transparent)]
    Wayland(#[from] vde_toolkit::wayland::Error),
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
