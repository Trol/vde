use std::{
    io,
    os::{
        fd::{AsFd, BorrowedFd, OwnedFd},
        unix::net::UnixListener,
    },
    sync::Arc,
};

use vde_input::Keys;
use wayland_server::Display;

use crate::{
    error::{Error, Result},
    session::Session,
    shell::{Guest, Shell},
};

pub struct Wayland {
    pub shell: Shell,
    display: Display<Shell>,
    door: UnixListener,
    session: Session,
}

impl Wayland {
    pub fn over(door: OwnedFd, keys: Keys) -> Result<Self> {
        let door = UnixListener::from(door);
        let display = Display::new().map_err(|source| Error::NoDisplay { source })?;

        door.set_nonblocking(true)
            .map_err(|source| Error::Clients { source })?;

        Ok(Self {
            shell: Shell::new(display.handle(), keys).map_err(|source| Error::Keymap { source })?,
            display,
            door,
            session: Session::of_this_process(),
        })
    }

    pub fn door(&self) -> BorrowedFd<'_> {
        self.door.as_fd()
    }

    pub fn clients(&self) -> BorrowedFd<'_> {
        self.display.as_fd()
    }

    pub fn let_in(&mut self) {
        loop {
            let entered = self.door.accept().and_then(|(client, _)| {
                let guest = Guest {
                    is_a_part: self.session.started(&client),
                };

                self.display.handle().insert_client(client, Arc::new(guest))
            });

            match entered {
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return,

                Err(error) => {
                    tracing::warn!(
                        error = &error as &dyn std::error::Error,
                        "a program was not let in"
                    );
                    return;
                }
            }
        }
    }

    pub fn hear(&mut self) -> Result<()> {
        self.display
            .dispatch_clients(&mut self.shell)
            .map_err(|source| Error::Clients { source })?;
        self.shell.answers_what_was_asked_of_colours();
        Ok(())
    }

    pub fn answer(&mut self) {
        if let Err(error) = self.display.flush_clients() {
            tracing::debug!(
                error = &error as &dyn std::error::Error,
                "a program was not answered"
            );
        }
    }
}
