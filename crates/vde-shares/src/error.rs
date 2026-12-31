use smb2::ErrorKind;

use crate::words;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}", words::wants_a_login(host))]
    WantsALogin { host: String, is_wrong: bool },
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

#[derive(Debug, thiserror::Error)]
pub enum KeyringError {
    #[error("{}", words::keyring_not_there(source))]
    NotThere {
        #[source]
        source: Box<zbus::Error>,
    },
    #[error("{}", words::keyring_refused(source))]
    Refused {
        #[source]
        source: Box<zbus::Error>,
    },
    #[error("{}", words::keyring_dismissed())]
    Dismissed,
    #[error("{}", words::keyring_garbled())]
    Garbled,
    #[error("{}", words::keyring_not_sealed(source))]
    NotSealed {
        #[source]
        source: vde_vault::Error,
    },
}

impl From<vde_secrets_client::Error> for KeyringError {
    fn from(error: vde_secrets_client::Error) -> Self {
        use vde_secrets_client::Error as Client;

        match error {
            Client::NotThere { source } => Self::NotThere { source },
            Client::Refused { source } => Self::Refused { source },
            Client::Dismissed => Self::Dismissed,
            Client::Garbled => Self::Garbled,
            Client::NotSealed { source } => Self::NotSealed { source },
        }
    }
}

impl Error {
    pub(crate) fn told_by(host: &str, share: Option<&str>, source: smb2::Error) -> Self {
        let host = host.to_owned();

        match source.kind() {
            ErrorKind::AuthRequired | ErrorKind::GuestSessionRefused => Self::WantsALogin {
                host,
                is_wrong: true,
            },
            ErrorKind::AccessDenied | ErrorKind::SigningRequired => Self::WantsALogin {
                host,
                is_wrong: false,
            },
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
