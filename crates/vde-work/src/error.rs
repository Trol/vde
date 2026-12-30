use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("could not read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("could not write {}", path.display())]
    Written {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{} is neither a file nor a folder", path.display())]
    NotAFile { path: PathBuf },
    #[error("{} cannot be put into itself", path.display())]
    IntoItself { path: PathBuf },
    #[error("{} is no name for a file", name.display())]
    NotAName { name: OsString },
    #[error("{} is too long for a file name", name.display())]
    TooLong { name: OsString },
    #[error("{} could not be put in the bin", path.display())]
    NotBinned {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{} could not be put in the bin, so it was not replaced", at.display())]
    NotReplaced {
        at: PathBuf,
        by: PathBuf,
        into: PathBuf,
    },
    #[error("nothing says where {} was", path.display())]
    NotKnownWhere { path: PathBuf },
    #[error("it was stopped")]
    Stopped,
    #[error("{share} of {host} could not be opened")]
    NotJoined {
        host: String,
        share: String,
        #[source]
        source: io::Error,
    },
    #[error("{} could not be let go", path.display())]
    NotParted {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{} is no share opened here", path.display())]
    NotAShare { path: PathBuf },
    #[error("nobody asks for this")]
    NobodyAsks,
    #[error("nobody in /etc/passwd has the number {person}")]
    NotKnownPerson { person: u32 },
    #[error("the bin at {} cannot be used safely", path.display())]
    UnsafeBin { path: PathBuf },
    #[error("it was not allowed")]
    NotAllowed,
    #[error("the helper could not be started")]
    NotHelped {
        #[source]
        source: io::Error,
    },
    #[error("the helper said something nobody understands")]
    NotUnderstood {
        #[source]
        source: postcard::Error,
    },
}

impl Error {
    pub fn read(path: &Path, source: io::Error) -> Self {
        Self::Read {
            path: path.to_path_buf(),
            source,
        }
    }

    pub fn written(path: &Path, source: io::Error) -> Self {
        Self::Written {
            path: path.to_path_buf(),
            source,
        }
    }

    pub fn told(&self) -> String {
        match std::error::Error::source(self) {
            Some(source) => format!("{self}: {source}"),
            None => self.to_string(),
        }
    }

    pub fn ends_it_all(&self) -> bool {
        match self {
            Self::Stopped => true,
            Self::Written { source, .. } => matches!(
                source.kind(),
                io::ErrorKind::StorageFull
                    | io::ErrorKind::QuotaExceeded
                    | io::ErrorKind::ReadOnlyFilesystem
            ),
            _ => false,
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
