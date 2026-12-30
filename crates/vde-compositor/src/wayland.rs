use std::{
    io,
    os::{
        fd::{AsFd, BorrowedFd, OwnedFd},
        unix::net::{UnixListener, UnixStream},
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
        let of = |client: &UnixStream| {
            if self.session.started(client) {
                Guest::Part
            } else {
                Guest::Program
            }
        };

        self.let_in_through(&self.door, of);

        for gate in self.shell.gates() {
            self.let_in_through(gate.listener(), |_| Guest::Sandboxed);
        }
    }

    fn let_in_through(&self, door: &UnixListener, who: impl Fn(&UnixStream) -> Guest) {
        loop {
            let entered = door.accept().and_then(|(client, _)| {
                let guest = who(&client);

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

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        io::{PipeWriter, pipe},
        os::{
            fd::{AsFd, OwnedFd},
            unix::net::{UnixListener, UnixStream},
        },
        path::PathBuf,
        process,
    };

    use vde_input::Keys;
    use wayland_client::{
        Connection, Dispatch, EventQueue, QueueHandle, delegate_noop,
        protocol::wl_registry::{self, WlRegistry},
    };
    use wayland_protocols::wp::security_context::v1::client::{
        wp_security_context_manager_v1::WpSecurityContextManagerV1,
        wp_security_context_v1::WpSecurityContextV1,
    };

    use super::Wayland;

    #[derive(Default)]
    struct Heard(Vec<(u32, String)>);

    impl Dispatch<WlRegistry, ()> for Heard {
        fn event(
            heard: &mut Self,
            _: &WlRegistry,
            event: wl_registry::Event,
            (): &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global {
                name, interface, ..
            } = event
            {
                heard.0.push((name, interface));
            }
        }
    }

    delegate_noop!(Heard: WpSecurityContextManagerV1);
    delegate_noop!(Heard: WpSecurityContextV1);

    struct Doors(PathBuf);

    impl Doors {
        fn at(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for Doors {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    struct Program {
        connection: Connection,
        queue: EventQueue<Heard>,
        registry: WlRegistry,
        heard: Heard,
    }

    impl Program {
        fn at(door: PathBuf, wayland: &mut Wayland) -> Self {
            let connection = Connection::from_socket(UnixStream::connect(door).unwrap()).unwrap();
            let queue = connection.new_event_queue();

            let registry = connection.display().get_registry(&queue.handle(), ());
            let mut program = Self {
                connection,
                queue,
                registry,
                heard: Heard::default(),
            };

            wayland.let_in();
            program.talks_to(wayland);
            program
        }

        fn talks_to(&mut self, wayland: &mut Wayland) {
            self.connection.flush().unwrap();
            wayland.hear().unwrap();
            wayland.answer();

            if let Some(guard) = self.queue.prepare_read() {
                let _ = guard.read();
            }

            self.queue.dispatch_pending(&mut self.heard).unwrap();
        }

        fn is_offered(&self, name: &str) -> bool {
            self.heard.0.iter().any(|(_, offered)| offered == name)
        }

        fn makes_a_sandbox(&mut self, at: &UnixListener, wayland: &mut Wayland) -> PipeWriter {
            let (ends, open) = pipe().unwrap();
            let handle = self.queue.handle();
            let name = self
                .heard
                .0
                .iter()
                .find(|(_, offered)| offered == "wp_security_context_manager_v1")
                .unwrap()
                .0;

            let manager: WpSecurityContextManagerV1 = self.registry.bind(name, 1, &handle, ());
            let sandbox = manager.create_listener(at.as_fd(), ends.as_fd(), &handle, ());

            sandbox.set_sandbox_engine("a.sandbox".to_owned());
            sandbox.commit();
            self.talks_to(wayland);
            open
        }
    }

    #[test]
    fn who_comes_out_of_a_sandbox_is_offered_nothing_that_looks_at_others() {
        const NOT_FOR_THEM: [&str; 11] = [
            "ext_data_control_manager_v1",
            "ext_foreign_toplevel_image_capture_source_manager_v1",
            "ext_foreign_toplevel_list_v1",
            "ext_image_copy_capture_manager_v1",
            "ext_output_image_capture_source_manager_v1",
            "ext_session_lock_manager_v1",
            "ext_workspace_manager_v1",
            "wp_security_context_manager_v1",
            "zwlr_layer_shell_v1",
            "zwlr_output_manager_v1",
            "zwlr_screencopy_manager_v1",
        ];

        let doors = Doors(env::temp_dir().join(format!("vde-doors-{}", process::id())));

        fs::create_dir_all(&doors.0).unwrap();

        let door = OwnedFd::from(UnixListener::bind(doors.at("door")).unwrap());
        let sandbox = UnixListener::bind(doors.at("sandbox")).unwrap();
        let mut wayland = Wayland::over(door, Keys::of(Some("us"), "", &[])).unwrap();

        let mut program = Program::at(doors.at("door"), &mut wayland);

        let open = program.makes_a_sandbox(&sandbox, &mut wayland);
        let inside = Program::at(doors.at("sandbox"), &mut wayland);

        for name in NOT_FOR_THEM {
            assert!(program.is_offered(name), "{name}");
            assert!(!inside.is_offered(name), "{name}");
        }

        assert!(inside.is_offered("xdg_wm_base"));
        assert!(!inside.is_offered("vde_shell_v1"));

        wayland.shell.shut_the_gates();

        assert_eq!(wayland.shell.gates().len(), 1);

        drop(open);
        wayland.shell.shut_the_gates();

        assert_eq!(wayland.shell.gates().len(), 0);
    }
}
