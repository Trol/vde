use vde_core::Edge;
use vde_protocol::client::{
    vde_shell_surface_v1::VdeShellSurfaceV1,
    vde_shell_v1::{self, VdeShellV1},
};
use wayland_client::{
    Proxy, QueueHandle,
    globals::{GlobalList, registry_queue_init},
    protocol::{wl_output::WlOutput, wl_surface::WlSurface},
};
use wayland_protocols::xdg::shell::client::xdg_surface::XdgSurface;

use crate::{Error, Result, Wire, popup::Raised, state::State};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Station {
    Panel { edge: Edge, thickness: u32 },
    Wallpaper,
    Overlay,
    Notices,
    Lock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen(u32);

#[derive(Clone, Debug)]
pub(crate) enum Frame {
    Window(XdgSurface),
    Part(VdeShellSurfaceV1),
    Popup(Raised),
}

impl Frame {
    pub fn is_seen_as(&self, (left, top, width, height): (i32, i32, i32, i32)) {
        match self {
            Self::Window(window) | Self::Popup(Raised { shell: window, .. }) => {
                window.set_window_geometry(left, top, width, height);
            }

            Self::Part(_) => {}
        }
    }

    pub fn acknowledge(&self, serial: u32) {
        match self {
            Self::Window(window) | Self::Popup(Raised { shell: window, .. }) => {
                window.ack_configure(serial);
            }

            Self::Part(part) => part.ack_configure(serial),
        }
    }

    pub fn destroy(&self) {
        match self {
            Self::Window(window) => window.destroy(),
            Self::Part(part) => part.destroy(),

            Self::Popup(Raised { shell, popup, .. }) => {
                popup.destroy();
                shell.destroy();
            }
        }
    }
}

impl Station {
    pub(crate) fn taken(
        self,
        screen: Screen,
        surface: &WlSurface,
        globals: &GlobalList,
        queue: &QueueHandle<State>,
    ) -> Result<VdeShellSurfaceV1> {
        const OUTPUT: u32 = 1;

        let shell: VdeShellV1 = globals
            .bind(queue, 1..=1, ())
            .map_err(|_| Error::NotOffered {
                interface: VdeShellV1::interface().name,
            })?;
        let output: WlOutput = globals.registry().bind(screen.0, OUTPUT, queue, ());

        let part = match self {
            Self::Wallpaper => shell.get_wallpaper(surface, &output, queue, ()),
            Self::Notices => shell.get_notices(surface, &output, queue, ()),
            Self::Overlay => shell.get_overlay(surface, &output, queue, ()),
            Self::Lock => shell.get_lock(surface, &output, queue, ()),
            Self::Panel { edge, thickness } => {
                shell.get_panel(surface, &output, named(edge), thickness, queue, ())
            }
        };

        shell.destroy();
        Ok(part)
    }
}

impl Wire {
    pub fn screens(&self) -> Result<Vec<Screen>> {
        let (globals, _) = registry_queue_init::<State>(&self.connection)
            .map_err(|source| Error::NoRegistry { source })?;

        Ok(globals.contents().with_list(|offered| {
            offered
                .iter()
                .filter(|global| global.interface == WlOutput::interface().name)
                .map(|global| Screen(global.name))
                .collect()
        }))
    }
}

const fn named(edge: Edge) -> vde_shell_v1::Edge {
    match edge {
        Edge::Top => vde_shell_v1::Edge::Top,
        Edge::Bottom => vde_shell_v1::Edge::Bottom,
        Edge::Left => vde_shell_v1::Edge::Left,
        Edge::Right => vde_shell_v1::Edge::Right,
    }
}
