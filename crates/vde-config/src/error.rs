use std::{io, path::PathBuf};

use crate::words;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}", words::settings_nowhere())]
    NoHome,
    #[error("{}", words::settings_unread(path.display()))]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{}", words::settings_not_settings(path.display()))]
    Parse {
        path: PathBuf,
        #[source]
        source: Box<toml::de::Error>,
    },
    #[error("{}", words::settings_unwritten(path.display()))]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{}", words::settings_left_as_it_is(path.display()))]
    Edit {
        path: PathBuf,
        #[source]
        source: Box<toml_edit::TomlError>,
    },
    #[error("changes of the settings are not heard")]
    Watch {
        #[source]
        source: io::Error,
    },
    #[error("{}", words::settings_too_new(found, known, path.display()))]
    TooNew {
        path: PathBuf,
        found: u32,
        known: u32,
    },
    #[error("{}", words::settings_busy(path.display()))]
    Busy { path: PathBuf },
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
