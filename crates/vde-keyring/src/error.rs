use crate::words;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("{}", words::the_keyring_is_locked())]
    Locked,

    #[error("{}", words::it_is_gone())]
    Gone,

    #[error("{why}")]
    Failed { why: String },

    #[error("{}", words::unreachable_title())]
    Unreached,

    #[error("{}", words::not_understood())]
    NotUnderstood,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NotSaved {
    #[error("{why}")]
    NotWritten { why: String },

    #[error("{why}")]
    KeyNotMade { why: String },

    #[error(transparent)]
    Refused(Refusal),
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NotBroughtBack {
    #[error("{}", words::not_the_copy_password())]
    NotThePassword,

    #[error("{}", words::not_a_copy())]
    NotACopy,

    #[error("{why}")]
    NotRead { why: String },

    #[error("{why}")]
    KeyNotMade { why: String },

    #[error(transparent)]
    Refused(Refusal),
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Toolkit(#[from] vde_toolkit::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
