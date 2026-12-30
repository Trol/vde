use std::{io, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{error::Error, said};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Why {
    Denied,
    NotBinned(#[serde(with = "said::path")] PathBuf),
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
            Error::NotBinned { path, .. } => Why::NotBinned(path),
            _ => Why::Other,
        };

        Self { told, why }
    }
}
