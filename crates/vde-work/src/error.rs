use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

use crate::words;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}", words::could_not_read(path.display()))]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{}", words::could_not_write(path.display()))]
    Written {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{}", words::neither_file_nor_folder(path.display()))]
    NotAFile { path: PathBuf },
    #[error("{}", words::into_itself(path.display()))]
    IntoItself { path: PathBuf },
    #[error("{}", words::not_a_name(name.display()))]
    NotAName { name: OsString },
    #[error("{}", words::name_too_long(name.display()))]
    TooLong { name: OsString },
    #[error("{}", words::not_binned(path.display()))]
    NotBinned {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{}", words::not_replaced(at.display()))]
    NotReplaced {
        at: PathBuf,
        by: PathBuf,
        into: PathBuf,
    },
    #[error("{}", words::not_known_where(path.display()))]
    NotKnownWhere { path: PathBuf },
    #[error("{}", words::was_stopped())]
    Stopped,
    #[error("{}", words::not_joined(host, share))]
    NotJoined {
        host: String,
        share: String,
        #[source]
        source: io::Error,
    },
    #[error("{}", words::not_parted(path.display()))]
    NotParted {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{}", words::not_a_share(path.display()))]
    NotAShare { path: PathBuf },
    #[error("{}", words::nobody_asks())]
    NobodyAsks,
    #[error("{}", words::not_known_person(person))]
    NotKnownPerson { person: u32 },
    #[error("{}", words::unsafe_bin(path.display()))]
    UnsafeBin { path: PathBuf },
    #[error("{}", words::not_allowed())]
    NotAllowed,
    #[error("{}", words::helper_not_started())]
    NotHelped {
        #[source]
        source: io::Error,
    },
    #[error("{}", words::helper_not_understood())]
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
