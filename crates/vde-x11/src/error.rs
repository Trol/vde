use std::io;

use wayland_client::{
    ConnectError as DesktopConnectError, DispatchError,
    backend::WaylandError,
    globals::{BindError, GlobalError},
};
use x11rb::errors::{ConnectError, ConnectionError, ReplyError, ReplyOrIdError};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("DISPLAY does not say which X display this is")]
    NoNumber,
    #[error("the desktop could not be reached")]
    NoDesktop {
        #[source]
        source: DesktopConnectError,
    },
    #[error("the desktop did not say what it offers")]
    Globals {
        #[source]
        source: GlobalError,
    },
    #[error("the desktop does not let this program manage windows of X11")]
    NotForUs {
        #[source]
        source: BindError,
    },
    #[error("the desktop is gone")]
    DesktopGone {
        #[source]
        source: Box<DispatchError>,
    },
    #[error("nothing can be read from the desktop")]
    Unread {
        #[source]
        source: Box<WaylandError>,
    },
    #[error("nothing can be waited for")]
    Waits {
        #[source]
        source: io::Error,
    },
    #[error("the X server could not be given its sockets")]
    Sockets {
        #[source]
        source: io::Error,
    },
    #[error("the X server could not be started")]
    NotStarted {
        #[source]
        source: io::Error,
    },
    #[error("the X server did not answer")]
    NoServer {
        #[source]
        source: Box<ConnectError>,
    },
    #[error("the X server is gone")]
    ServerGone {
        #[source]
        source: ConnectionError,
    },
    #[error("the X server did not do what a window manager needs")]
    NotManaged {
        #[source]
        source: Box<ReplyError>,
    },
    #[error("the X server has no names left for windows")]
    NoNames {
        #[source]
        source: Box<ReplyOrIdError>,
    },
}

impl From<ConnectionError> for Error {
    fn from(source: ConnectionError) -> Self {
        Self::ServerGone { source }
    }
}

impl From<ReplyError> for Error {
    fn from(source: ReplyError) -> Self {
        Self::NotManaged {
            source: Box::new(source),
        }
    }
}

impl From<ReplyOrIdError> for Error {
    fn from(source: ReplyOrIdError) -> Self {
        Self::NoNames {
            source: Box::new(source),
        }
    }
}
