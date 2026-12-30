use std::{io, path::PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Toolkit(#[from] vde_toolkit::Error),
    #[error(transparent)]
    Wayland(#[from] vde_toolkit::wayland::Error),
    #[error(transparent)]
    Programs(#[from] vde_programs::Error),
    #[error("no program opens links")]
    NothingOpensLinks,
    #[error("there is no folder for pictures")]
    NoFolderForPictures,
    #[error("what was chosen is no picture")]
    NoPicture,
    #[error("the picture was not saved in {}", folder.display())]
    NotSaved {
        folder: PathBuf,
        #[source]
        source: io::Error,
    },
}

impl Error {
    pub fn is_of_a_lost_connection(&self) -> bool {
        match self {
            Self::Toolkit(error) => error.is_of_a_lost_connection(),
            Self::Wayland(error) => error.is_of_a_lost_connection(),
            Self::Programs(_)
            | Self::NothingOpensLinks
            | Self::NoFolderForPictures
            | Self::NoPicture
            | Self::NotSaved { .. } => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
