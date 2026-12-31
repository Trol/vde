use std::io;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("it takes the address of one computer, as sftp://person@host:port/folder")]
    NoComputer,
    #[error("the signals to end by are not heard")]
    NotHeard {
        #[source]
        source: io::Error,
    },
    #[error("the folder was no longer served")]
    NotServed {
        #[source]
        source: io::Error,
    },
}
