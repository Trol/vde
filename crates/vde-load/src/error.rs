use rustix::io::Errno;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the process {pid} is not there any more")]
    Gone { pid: u32 },
    #[error("the process {pid} belongs to somebody else")]
    NotAllowed { pid: u32 },
    #[error("the process {pid} could not be reached: {source}")]
    NotReached {
        pid: u32,
        #[source]
        source: Errno,
    },
}

impl Error {
    pub(crate) const fn of(pid: u32, source: Errno) -> Self {
        match source {
            Errno::SRCH => Self::Gone { pid },
            Errno::PERM | Errno::ACCESS => Self::NotAllowed { pid },
            source => Self::NotReached { pid, source },
        }
    }
}
