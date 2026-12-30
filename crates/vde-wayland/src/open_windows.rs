use std::thread;

use vde_protocol::client::{
    vde_shell_v1::VdeShellV1,
    vde_window_v1::{self, State, VdeWindowV1},
    vde_windows_v1::{self, VdeWindowsV1},
};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop,
    event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::wl_registry::{self, WlRegistry},
};

use crate::{Error, Result};

#[derive(Clone, Debug)]
pub struct OpenWindow {
    pub title: String,
    pub app_id: String,
    pub is_active: bool,
    pub is_minimized: bool,
    raw: VdeWindowV1,
    connection: Connection,
}

#[derive(Debug)]
pub struct OpenWindows {
    queue: EventQueue<Heard>,
    heard: Heard,
}

#[derive(Debug)]
struct Heard {
    connection: Connection,
    open: Vec<OpenWindow>,
    is_all_said: bool,
}

impl OpenWindow {
    pub fn activate(&self) {
        self.raw.activate();
        let _ = self.connection.flush();
    }

    pub fn minimize(&self) {
        self.raw.minimize();
        let _ = self.connection.flush();
    }
}

impl OpenWindows {
    pub fn watched() -> Result<Self> {
        let connection =
            Connection::connect_to_env().map_err(|source| Error::NoCompositor { source })?;
        let (globals, queue) = registry_queue_init::<Heard>(&connection)
            .map_err(|source| Error::NoRegistry { source })?;
        let handle = queue.handle();
        let shell: VdeShellV1 =
            globals
                .bind(&handle, 1..=1, ())
                .map_err(|_| Error::NotOffered {
                    interface: VdeShellV1::interface().name,
                })?;

        shell.get_windows(&handle, ());
        shell.destroy();

        Ok(Self {
            queue,
            heard: Heard {
                connection,
                open: Vec::new(),
                is_all_said: false,
            },
        })
    }

    pub fn tell(mut self, told: impl Fn(Vec<OpenWindow>) + Send + 'static) {
        thread::spawn(move || {
            while self.queue.blocking_dispatch(&mut self.heard).is_ok() {
                if std::mem::take(&mut self.heard.is_all_said) {
                    told(self.heard.open.clone());
                }
            }
        });
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Heard {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Heard: VdeShellV1);

impl Dispatch<VdeWindowsV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &VdeWindowsV1,
        event: vde_windows_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            vde_windows_v1::Event::Window { id } => heard.open.push(OpenWindow {
                title: String::new(),
                app_id: String::new(),
                is_active: false,
                is_minimized: false,
                raw: id,
                connection: heard.connection.clone(),
            }),
            vde_windows_v1::Event::Done => heard.is_all_said = true,
            _ => {}
        }
    }

    event_created_child!(Self, VdeWindowsV1, [
        vde_windows_v1::EVT_WINDOW_OPCODE => (VdeWindowV1, ()),
    ]);
}

impl Dispatch<VdeWindowV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        raw: &VdeWindowV1,
        event: vde_window_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(at) = heard.open.iter().position(|window| window.raw == *raw) else {
            return;
        };
        let window = &mut heard.open[at];

        match event {
            vde_window_v1::Event::Title { title } => window.title = title,
            vde_window_v1::Event::AppId { app_id } => window.app_id = app_id,

            vde_window_v1::Event::State {
                state: WEnum::Value(state),
            } => {
                window.is_active = state == State::Active;
                window.is_minimized = state == State::Minimized;
            }

            vde_window_v1::Event::Closed => {
                raw.destroy();
                heard.open.remove(at);
            }

            _ => {}
        }
    }
}
