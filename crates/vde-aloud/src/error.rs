use std::{io, result};

pub type Result<T> = result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no thread to talk to screen readers: {source}")]
    NoThread { source: io::Error },
    #[error("the session bus was not reached: {source}")]
    NoSessionBus { source: zbus::Error },
    #[error("the session bus did not say whether somebody listens: {source}")]
    NotWatched { source: zbus::Error },
    #[error("the accessibility bus gave no address: {source}")]
    NoAddress { source: zbus::Error },
    #[error("the accessibility bus at {address} was not reached: {source}")]
    NoAccessibilityBus {
        address: String,
        source: zbus::Error,
    },
    #[error("the registry of screen readers did not take this program in: {source}")]
    NotEmbedded { source: zbus::Error },
    #[error("{member} was not sent to screen readers: {source}")]
    NotSent {
        member: &'static str,
        source: zbus::Error,
    },
    #[error("a question of a screen reader was not answered: {source}")]
    NotAnswered { source: zbus::Error },
}
