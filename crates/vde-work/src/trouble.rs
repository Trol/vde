use std::{io, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{error::Error, said};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Why {
    Denied,
    TooLong,
    NotBinned(#[serde(with = "said::path")] PathBuf),
    NotReplaced {
        #[serde(with = "said::path")]
        by: PathBuf,
        #[serde(with = "said::path")]
        into: PathBuf,
    },
    Locked(#[serde(with = "said::path")] PathBuf),
    WrongPassword(#[serde(with = "said::path")] PathBuf),
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Trouble {
    pub told: String,
    pub why: Why,
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        let told = error.told();
        let why = match error {
            Error::Read { source, .. }
            | Error::Written { source, .. }
            | Error::NotBinned { source, .. }
            | Error::NotJoined { source, .. }
                if source.kind() == io::ErrorKind::PermissionDenied =>
            {
                Why::Denied
            }

            Error::TooLong { .. } => Why::TooLong,
            Error::Locked { path } => Why::Locked(path),
            Error::WrongPassword { path } => Why::WrongPassword(path),
            Error::NotBinned { path, .. } => Why::NotBinned(path),
            Error::NotReplaced { by, into, .. } => Why::NotReplaced { by, into },
            _ => Why::Other,
        };

        Self { told, why }
    }
}
