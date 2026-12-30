use vde_core::{Rect, Size};
use vde_wm::{Placement, Window, WindowId};
use wayland_protocols::xdg::shell::server::{
    xdg_popup::{self, XdgPopup},
    xdg_positioner::{self, XdgPositioner},
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, State, WmCapabilities, XdgToplevel},
    xdg_wm_base::{self, XdgWmBase},
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, backend::ClientId,
};

use super::{
    Shell,
    seat::Edges,
    surface::{Role, Surface, SurfaceId},
};

const BOUNDS_SINCE: u32 = 4;
const CAPABILITIES_SINCE: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Told {
    serial: u32,
    placement: Placement,
    size: Option<Size>,
    is_focused: bool,
    is_resized: bool,
}

#[derive(Debug)]
pub struct Toplevel {
    pub surface: SurfaceId,
    pub geometry: Option<Rect>,
    pub asked: Option<Size>,
    pub held: Option<(Edges, Rect)>,
    pub is_resized: bool,
    least: Size,
    most: Size,
    raw: XdgToplevel,
    shell: XdgSurface,
    wanted: Placement,
    told: Vec<Told>,
    accepted: Option<Placement>,
}

impl Toplevel {
    const fn new(surface: SurfaceId, raw: XdgToplevel, shell: XdgSurface) -> Self {
        Self {
            surface,
            geometry: None,
            asked: None,
            held: None,
            is_resized: false,
            least: Size {
                width: 0,
                height: 0,
            },
            most: Size {
                width: 0,
                height: 0,
            },
            raw,
            shell,
            wanted: Placement::Floating,
            told: Vec::new(),
            accepted: None,
        }
    }

    pub fn bounded(&self, size: Size) -> Size {
        const SMALLEST: i32 = 32;

        let within = |length: i32, least: i32, most: i32| {
            let least = least.max(SMALLEST);
            let most = if most > 0 { most.max(least) } else { i32::MAX };

            length.clamp(least, most)
        };

        Size {
            width: within(size.width, self.least.width, self.most.width),
            height: within(size.height, self.least.height, self.most.height),
        }
    }

    fn accept(&mut self, serial: u32) -> bool {
        let Some(at) = self.told.iter().position(|told| told.serial == serial) else {
            return false;
        };

        self.accepted = Some(self.told[at].placement);
        self.told.drain(..at);
        true
    }

    fn has_followed(&self) -> bool {
        !self.is_resized && self.told.len() == 1
    }

    fn start_over(&mut self) {
        self.told.clear();
        self.accepted = None;
        self.asked = None;
        self.held = None;
    }
}

impl Shell {
    pub(super) fn settle(&mut self, window: WindowId) {
        let Some(toplevel) = self.toplevels.get_mut(&window) else {
            return;
        };
        let Some(surface) = self.surfaces.get(&toplevel.surface) else {
            return;
        };

        let Some(whole) = surface.size() else {
            if self.desktop.close(window).is_some() {
                toplevel.start_over();
                self.tell_windows();
            } else if toplevel.told.is_empty() {
                self.tell(window);
            }

            return;
        };

        let Some(accepted) = toplevel.accepted else {
            toplevel.shell.post_error(
                xdg_surface::Error::UnconfiguredBuffer,
                "a window has a picture only after it was told its size",
            );
            return;
        };

        let size = toplevel.geometry.map_or(whole, |geometry| geometry.size);
        let placement = toplevel.wanted;
        let held = toplevel.held;

        if let Some(known) = self.desktop.window_mut(window) {
            if accepted == Placement::Floating {
                known.floating = held.map_or(
                    Rect {
                        size,
                        ..known.floating
                    },
                    |(edges, from)| Rect {
                        origin: edges.origin(from, size),
                        size,
                    },
                );
            }

            if toplevel.has_followed() {
                toplevel.asked = None;
                toplevel.held = None;
            }

            return;
        }

        self.desktop.open(Window {
            id: window,
            floating: self.desktop.place_for(size, self.home()),
            placement,
        });
        self.enter_screens(window);
        self.tell_windows();
    }

    pub(super) fn tell_windows(&mut self) {
        let known: Vec<WindowId> = self
            .toplevels
            .iter()
            .filter(|(_, toplevel)| !toplevel.told.is_empty())
            .map(|(window, _)| *window)
            .collect();

        for window in known {
            self.tell(window);
        }

        self.focus();
    }

    fn tell(&mut self, window: WindowId) {
        let home = self.home();
        let is_focused = self
            .desktop
            .focused()
            .is_some_and(|focused| focused.id == window);
        let known = self.desktop.window_mut(window).copied();
        let serial = self.next_serial();
        let Some(toplevel) = self.toplevels.get_mut(&window) else {
            return;
        };

        let placement = toplevel.wanted;
        let before = toplevel.told.last();
        let told = Told {
            serial,
            placement,
            size: toplevel.asked,
            is_focused,
            is_resized: toplevel.is_resized,
        };

        if before.is_some_and(|before| Told { serial, ..*before } == told) {
            return;
        }

        let raw = &toplevel.raw;
        let size = match (placement, known) {
            (Placement::Floating, None) => Size::default(),
            (Placement::Floating, Some(known)) => toplevel.asked.unwrap_or(known.floating.size),
            (Placement::Maximized | Placement::Fullscreen, _) => home.size,
        };

        if before.is_none() {
            if raw.version() >= CAPABILITIES_SINCE {
                raw.wm_capabilities(packed(
                    [WmCapabilities::Maximize, WmCapabilities::Fullscreen].map(u32::from),
                ));
            }

            if raw.version() >= BOUNDS_SINCE {
                raw.configure_bounds(home.size.width, home.size.height);
            }
        }

        let states = [
            (is_focused, State::Activated),
            (toplevel.is_resized, State::Resizing),
            (placement == Placement::Maximized, State::Maximized),
            (placement == Placement::Fullscreen, State::Fullscreen),
        ];

        raw.configure(
            size.width,
            size.height,
            packed(
                states
                    .into_iter()
                    .filter(|(holds, _)| *holds)
                    .map(|(_, state)| u32::from(state)),
            ),
        );
        toplevel.shell.configure(serial);
        toplevel.told.push(told);
    }

    fn put(&mut self, window: WindowId, placement: Placement) {
        self.let_go_of(window);

        let Some(toplevel) = self.toplevels.get_mut(&window) else {
            return;
        };

        toplevel.wanted = placement;
        toplevel.asked = None;
        toplevel.held = None;

        if let Some(known) = self.desktop.window_mut(window) {
            known.placement = placement;
            self.is_stale = true;
        }

        self.tell_windows();
    }

    fn close(&mut self, window: WindowId) {
        self.toplevels.remove(&window);

        if self.desktop.close(window).is_some() {
            self.is_stale = true;
            self.tell_windows();
        }
    }
}

fn packed(values: impl IntoIterator<Item = u32>) -> Vec<u8> {
    values.into_iter().flat_map(u32::to_ne_bytes).collect()
}

impl GlobalDispatch<XdgWmBase, ()> for Shell {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<XdgWmBase>,
        (): &(),
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
    }
}

impl Dispatch<XdgWmBase, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &XdgWmBase,
        request: xdg_wm_base::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            xdg_wm_base::Request::CreatePositioner { id } => {
                data.init(id, ());
            }

            xdg_wm_base::Request::GetXdgSurface { id, surface } => {
                let Some(&known) = surface.data::<SurfaceId>() else {
                    return;
                };
                let made = data.init(id, known);
                let Some(surface) = shell.surfaces.get_mut(&known) else {
                    return;
                };

                if surface.part().is_some() || surface.shell.is_some() {
                    raw.post_error(
                        xdg_wm_base::Error::Role,
                        "the surface is something else already",
                    );
                } else if surface.size().is_some() || surface.pending.attached.is_some() {
                    made.post_error(
                        xdg_surface::Error::UnconfiguredBuffer,
                        "the surface has a picture already",
                    );
                } else {
                    surface.shell = Some(made);
                }
            }

            _ => {}
        }
    }
}

impl Dispatch<XdgPositioner, ()> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &XdgPositioner,
        _: xdg_positioner::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<XdgSurface, SurfaceId> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &XdgSurface,
        request: xdg_surface::Request,
        id: &SurfaceId,
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let role = shell.surfaces.get(id).and_then(|surface| surface.role);

        match request {
            xdg_surface::Request::GetToplevel { id: new } => {
                let window = match role {
                    Some(Role::Toplevel { window }) => window,
                    _ => WindowId(shell.next_number()),
                };
                let made = data.init(new, window);
                let is_free = matches!(role, None | Some(Role::Toplevel { .. }))
                    && !shell.toplevels.contains_key(&window);

                if !is_free {
                    raw.post_error(
                        xdg_surface::Error::AlreadyConstructed,
                        "the surface is something already",
                    );
                    return;
                }

                if let Some(surface) = shell.surfaces.get_mut(id) {
                    surface.role = Some(Role::Toplevel { window });
                }

                shell
                    .toplevels
                    .insert(window, Toplevel::new(*id, made, raw.clone()));
            }

            xdg_surface::Request::GetPopup { id: new, .. } => {
                let popup = data.init(new, ());

                if !matches!(role, None | Some(Role::Popup)) {
                    raw.post_error(
                        xdg_surface::Error::AlreadyConstructed,
                        "the surface is something already",
                    );
                    return;
                }

                if let Some(surface) = shell.surfaces.get_mut(id) {
                    surface.role = Some(Role::Popup);
                }

                popup.popup_done();
            }

            xdg_surface::Request::SetWindowGeometry {
                x,
                y,
                width,
                height,
            } => {
                if width <= 0 || height <= 0 {
                    raw.post_error(
                        xdg_surface::Error::InvalidSize,
                        "a window is not without a size",
                    );
                } else if let Some(surface) = shell.surfaces.get_mut(id) {
                    surface.pending.geometry = Some(Rect::new(x, y, width, height));
                }
            }

            xdg_surface::Request::AckConfigure { serial } => {
                let Some(Role::Toplevel { window }) = role else {
                    return;
                };
                let was_told = shell
                    .toplevels
                    .get_mut(&window)
                    .is_none_or(|toplevel| toplevel.accept(serial));

                if !was_told {
                    raw.post_error(
                        xdg_surface::Error::InvalidSerial,
                        "the window was never told that",
                    );
                }
            }

            xdg_surface::Request::Destroy => {
                let is_used = matches!(role, Some(Role::Toplevel { window })
                    if shell.toplevels.contains_key(&window));

                if is_used {
                    raw.post_error(
                        xdg_surface::Error::DefunctRoleObject,
                        "the window goes before what it is made of",
                    );
                }
            }

            _ => {}
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, _: &XdgSurface, id: &SurfaceId) {
        if let Some(surface) = shell.surfaces.get_mut(id) {
            surface.shell = None;
        }
    }
}

impl Dispatch<XdgPopup, ()> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &XdgPopup,
        _: xdg_popup::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<XdgToplevel, WindowId> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        _: &XdgToplevel,
        request: xdg_toplevel::Request,
        window: &WindowId,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        match request {
            xdg_toplevel::Request::Move { .. } => shell.begin_to_move(*window),
            xdg_toplevel::Request::Resize { edges, .. } => shell.begin_to_resize(*window, edges),

            xdg_toplevel::Request::SetMinSize { width, height } => {
                if let Some(toplevel) = shell.toplevels.get_mut(window) {
                    toplevel.least = Size { width, height };
                }
            }

            xdg_toplevel::Request::SetMaxSize { width, height } => {
                if let Some(toplevel) = shell.toplevels.get_mut(window) {
                    toplevel.most = Size { width, height };
                }
            }

            xdg_toplevel::Request::SetMaximized => shell.put(*window, Placement::Maximized),
            xdg_toplevel::Request::SetFullscreen { .. } => {
                shell.put(*window, Placement::Fullscreen);
            }

            xdg_toplevel::Request::UnsetMaximized | xdg_toplevel::Request::UnsetFullscreen => {
                shell.put(*window, Placement::Floating);
            }

            _ => {}
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, _: &XdgToplevel, window: &WindowId) {
        shell.close(*window);
    }
}

impl Shell {
    fn enter_screens(&self, window: WindowId) {
        let surface = self
            .toplevels
            .get(&window)
            .and_then(|toplevel| self.surfaces.get(&toplevel.surface));

        if let Some(Surface { raw, .. }) = surface {
            for output in self.screens.iter().take(1).flat_map(|screen| &screen.bound) {
                if output.client() == raw.client() {
                    raw.enter(output);
                }
            }
        }
    }
}
