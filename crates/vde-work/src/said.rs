pub mod path {
    use std::{
        ffi::{OsStr, OsString},
        path::{Path, PathBuf},
    };

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(path: &Path, into: S) -> Result<S::Ok, S::Error> {
        let path: &OsStr = path.as_os_str();

        path.serialize(into)
    }

    pub fn deserialize<'a, D: Deserializer<'a>>(from: D) -> Result<PathBuf, D::Error> {
        OsString::deserialize(from).map(PathBuf::from)
    }
}

pub mod paths {
    use std::{
        ffi::{OsStr, OsString},
        path::PathBuf,
    };

    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(paths: &[PathBuf], into: S) -> Result<S::Ok, S::Error> {
        into.collect_seq(paths.iter().map(|path| -> &OsStr { path.as_os_str() }))
    }

    pub fn deserialize<'a, D: Deserializer<'a>>(from: D) -> Result<Vec<PathBuf>, D::Error> {
        let paths: Vec<OsString> = Vec::deserialize(from)?;

        Ok(paths.into_iter().map(PathBuf::from).collect())
    }
}
