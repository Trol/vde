use std::{io, path::PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{} cannot be read: {source}", path.display())]
    NotRead { path: PathBuf, source: io::Error },

    #[error("{} is longer than any wallet", path.display())]
    TooLong { path: PathBuf },

    #[error("no copy can be laid down in {}: {source}", folder.display())]
    NotCopied { folder: PathBuf, source: io::Error },

    #[error("the password does not open it")]
    NotThePassword,

    #[error("it is sealed with a key of GnuPG")]
    SealedWithGnuPg,

    #[error("the salt that belongs to it is missing")]
    NoSalt,

    #[error("it is no wallet of a kind that is known: {source}")]
    NotAWallet { source: kwallet_parser::Error },

    #[error("it is no keyring of GNOME")]
    NotAKeyring,

    #[error("it is written in a way that is not known: {written_as:?}")]
    WrittenAnotherWay { written_as: [u8; 4] },

    #[error("it wants its password mixed {rounds} times")]
    TooManyRounds { rounds: u32 },

    #[error("an attribute is of a kind that is not known: {kind}")]
    OfAnUnknownKind { kind: u32 },

    #[error("it ends too early")]
    CutShort,

    #[error("what its entries are found by is not understood: {source}")]
    AttributesNotUnderstood { source: serde_json::Error },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl From<kwallet_parser::Error> for Error {
    fn from(source: kwallet_parser::Error) -> Self {
        use kwallet_parser::{CipherType, Error as Parser};

        match source {
            Parser::DecryptionFailed
            | Parser::HashValidationFailed
            | Parser::InvalidDataStructure
            | Parser::Utf8(_) => Self::NotThePassword,
            Parser::UnsupportedCipher(CipherType::GPG) => Self::SealedWithGnuPg,
            Parser::InvalidSalt => Self::NoSalt,
            source => Self::NotAWallet { source },
        }
    }
}
