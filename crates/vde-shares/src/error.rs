use smb2::ErrorKind;

use crate::words;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}", words::wants_a_login(host))]
    WantsALogin { host: String },
    #[error("{}", words::host_not_found(host))]
    NotFound { host: String },
    #[error("{}", words::no_such_share(host, share))]
    NoSuchShare { host: String, share: String },
    #[error("{}", words::no_answer(host))]
    NoAnswer { host: String },
    #[error("{}", words::refused(host, source))]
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
