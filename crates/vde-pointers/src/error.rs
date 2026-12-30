use std::{io, path::PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("say into which folder the pointers go")]
    NoFolder,
    #[error("the pointer {name} could not be drawn")]
    Drawing {
        name: &'static str,
        #[source]
        source: vde_picture::Error,
    },
    #[error("could not write {}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}
