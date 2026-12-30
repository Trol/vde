use smb2::ErrorKind;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{host} wants to know who you are")]
    WantsALogin { host: String },
    #[error("{host} could not be found")]
    NotFound { host: String },
    #[error("{host} shares nothing called {share}")]
    NoSuchShare { host: String, share: String },
    #[error("{host} did not answer")]
    NoAnswer { host: String },
    #[error("{host} refused: {source}")]
    Refused {
        host: String,
        #[source]
        source: Box<smb2::Error>,
    },
}

impl Error {
    pub(crate) fn told_by(host: &str, share: Option<&str>, source: smb2::Error) -> Self {
        let host = host.to_owned();

        match source.kind() {
            ErrorKind::AuthRequired
            | ErrorKind::AccessDenied
            | ErrorKind::SigningRequired
            | ErrorKind::GuestSessionRefused => Self::WantsALogin { host },
            ErrorKind::HostLookupFailed => Self::NotFound { host },
            ErrorKind::ConnectionLost | ErrorKind::TimedOut => Self::NoAnswer { host },

            kind => match share {
                Some(share) if kind == ErrorKind::NotFound => Self::NoSuchShare {
                    host,
                    share: share.to_owned(),
                },
                _ => Self::Refused {
                    host,
                    source: Box::new(source),
                },
            },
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
