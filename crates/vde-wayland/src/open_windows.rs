use std::thread;

use vde_protocol::client::{
    vde_shell_v1::VdeShellV1,
    vde_window_v1::{self, State, VdeWindowV1},
    vde_windows_v1::{self, VdeWindowsV1},
};
use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, WEnum, delegate_noop, event_created_child,
    globals::GlobalListContents,
    protocol::wl_registry::{self, WlRegistry},
};

use crate::{
    Result,
    summons::{Bell, Reached},
};

#[derive(Clone, Debug)]
pub struct OpenWindow {
    pub title: String,
    pub app_id: String,
    pub screen: String,
    pub is_active: bool,
    pub is_minimized: bool,
    pub is_hung: bool,
    pub asks_to_be_seen: bool,
    raw: VdeWindowV1,
    connection: Connection,
}

#[derive(Clone, Debug, Default)]
pub struct Open {
    pub windows: Vec<OpenWindow>,
    pub kept_lit_by: Option<String>,
    pub films: u32,
}

#[derive(Debug)]
pub struct OpenWindows {
    queue: EventQueue<Heard>,
    shell: VdeShellV1,
    heard: Heard,
}

#[derive(Debug)]
struct Heard {
    connection: Connection,
    open: Open,
    is_all_said: bool,
}

impl OpenWindow {
    pub fn activate(&self) {
        self.raw.activate();
        let _ = self.connection.flush();
    }

    pub fn close(&self) {
        self.raw.close();
        let _ = self.connection.flush();
    }

    pub fn end(&self) {
        self.raw.end();
        let _ = self.connection.flush();
    }

    pub fn minimize(&self) {
        self.raw.minimize();
        let _ = self.connection.flush();
    }
}

impl OpenWindows {
    pub fn watched() -> Result<Self> {
        let Reached {
            connection,
            queue,
            shell,
        } = Reached::new()?;

        shell.get_windows(&queue.handle(), ());

        Ok(Self {
            queue,
            shell,
            heard: Heard {
                connection,
                open: Open::default(),
                is_all_said: false,
            },
        })
    }

    pub fn bell(&self) -> Bell {
        Bell {
            shell: self.shell.clone(),
            connection: self.heard.connection.clone(),
        }
    }

    pub fn tell(mut self, told: impl Fn(Open) -> bool + Send + 'static) {
        thread::spawn(move || {
            while self.queue.blocking_dispatch(&mut self.heard).is_ok() {
                if std::mem::take(&mut self.heard.is_all_said) && !told(self.heard.open.clone()) {
                    return;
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
            vde_windows_v1::Event::Window { id } => heard.open.windows.push(OpenWindow {
                title: String::new(),
                app_id: String::new(),
                screen: String::new(),
                is_active: false,
                is_minimized: false,
                is_hung: false,
                asks_to_be_seen: false,
                raw: id,
                connection: heard.connection.clone(),
            }),
            vde_windows_v1::Event::Films { count } => heard.open.films = count,
            vde_windows_v1::Event::KeptLit { program } => {
                heard.open.kept_lit_by = Some(program).filter(|program| !program.is_empty());
            }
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
        let Some(at) = heard
            .open
            .windows
            .iter()
            .position(|window| window.raw == *raw)
        else {
            return;
        };
        let window = &mut heard.open.windows[at];

        match event {
            vde_window_v1::Event::Title { title } => window.title = title,
            vde_window_v1::Event::AppId { app_id } => window.app_id = app_id,
            vde_window_v1::Event::Screen { name } => window.screen = name,

            vde_window_v1::Event::State {
                state: WEnum::Value(state),
            } => {
                window.is_active = state == State::Active;
                window.is_minimized = state == State::Minimized;
            }

            vde_window_v1::Event::Answers { is_answering } => window.is_hung = is_answering == 0,
            vde_window_v1::Event::Asks { is_asking } => window.asks_to_be_seen = is_asking == 1,

            vde_window_v1::Event::Closed => {
                raw.destroy();
                heard.open.windows.remove(at);
            }

            _ => {}
        }
    }
}
