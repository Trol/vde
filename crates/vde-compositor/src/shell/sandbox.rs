use std::os::{
    fd::{AsFd, BorrowedFd, OwnedFd},
    unix::net::UnixListener,
};

use parking_lot::Mutex;
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    net::{AddressFamily, sockopt},
};
use vde_kin::Kin;
use wayland_protocols::wp::security_context::v1::server::{
    wp_security_context_manager_v1::{self, WpSecurityContextManagerV1},
    wp_security_context_v1::{self, WpSecurityContextV1},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, Resource, backend::ClientData};

use super::Shell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guest {
    Part,
    Helper,
    Program,
    X11,
    Sandboxed,
}

#[derive(Debug)]
pub struct Gate {
    listener: UnixListener,
    until: OwnedFd,
}

#[derive(Debug, Default)]
struct Said {
    engine: bool,
    app: bool,
    instance: bool,
}

#[derive(Debug)]
pub struct Making(Mutex<Stage>);

#[derive(Debug)]
enum Stage {
    Told(Said, Option<Gate>),
    Done,
}

impl ClientData for Guest {}

impl From<Kin> for Guest {
    fn from(kin: Kin) -> Self {
        match kin {
            Kin::Part => Self::Part,
            Kin::Helper => Self::Helper,
            Kin::Stranger => Self::Program,
        }
    }
}

impl Guest {
    pub fn is_a_part(client: &Client) -> bool {
        client.get_data::<Self>() == Some(&Self::Part)
    }
}

impl Gate {
    fn over(listener: OwnedFd, until: OwnedFd) -> Option<Self> {
        let is_of_this_machine =
            sockopt::socket_domain(&listener).is_ok_and(|domain| domain == AddressFamily::UNIX);
        let is_open = sockopt::socket_acceptconn(&listener).unwrap_or(false);

        if !is_of_this_machine || !is_open {
            return None;
        }

        let listener = UnixListener::from(listener);

        listener.set_nonblocking(true).ok()?;
        Some(Self { listener, until })
    }

    pub const fn listener(&self) -> &UnixListener {
        &self.listener
    }

    fn is_shut(&self) -> bool {
        let mut polled = [PollFd::new(&self.until, PollFlags::empty())];

        poll(&mut polled, Some(&Timespec::default())).is_ok() && !polled[0].revents().is_empty()
    }
}

impl Shell {
    pub fn gates(&self) -> &[Gate] {
        &self.gates
    }

    pub fn gates_shut_by(&self) -> impl Iterator<Item = BorrowedFd<'_>> {
        self.gates.iter().map(|gate| gate.until.as_fd())
    }

    pub fn shut_the_gates(&mut self) {
        self.gates.retain(|gate| !gate.is_shut());
    }
}

impl Dispatch<WpSecurityContextManagerV1, ()> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        raw: &WpSecurityContextManagerV1,
        request: wp_security_context_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let wp_security_context_manager_v1::Request::CreateListener {
            id,
            listen_fd,
            close_fd,
        } = request
        {
            let gate = Gate::over(listen_fd, close_fd);
            let is_one = gate.is_some();
            let stage = Stage::Told(Said::default(), gate);

            data.init(id, Making(Mutex::new(stage)));

            if !is_one {
                raw.post_error(
                    wp_security_context_manager_v1::Error::InvalidListenFd,
                    "nobody listens there",
                );
            }
        }
    }
}

impl Dispatch<WpSecurityContextV1, Making> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &WpSecurityContextV1,
        request: wp_security_context_v1::Request,
        making: &Making,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let mut stage = making.0.lock();

        if matches!(request, wp_security_context_v1::Request::Destroy) {
            return;
        }

        let Stage::Told(said, gate) = &mut *stage else {
            raw.post_error(
                wp_security_context_v1::Error::AlreadyUsed,
                "the sandbox is made already",
            );
            return;
        };

        let was_said = match request {
            wp_security_context_v1::Request::SetSandboxEngine { .. } => &mut said.engine,
            wp_security_context_v1::Request::SetAppId { .. } => &mut said.app,
            wp_security_context_v1::Request::SetInstanceId { .. } => &mut said.instance,

            wp_security_context_v1::Request::Commit => {
                shell.gates.extend(gate.take());
                *stage = Stage::Done;
                return;
            }

            _ => return,
        };

        if std::mem::replace(was_said, true) {
            raw.post_error(
                wp_security_context_v1::Error::AlreadySet,
                "that was said already",
            );
        }
    }
}
