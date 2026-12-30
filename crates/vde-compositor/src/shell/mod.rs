mod clipboard;
mod compositor;
mod popup;
mod screens;
mod seat;
mod shm;
mod surface;
#[cfg(test)]
mod tests;
mod window;

use std::{collections::HashMap, io, mem, time::Duration};

use vde_core::{Point, Rect, Size};
use vde_input::Keys;
use vde_wm::{Desktop, Rules, WindowId};
use wayland_protocols::xdg::shell::server::{
    xdg_positioner::XdgPositioner, xdg_wm_base::XdgWmBase,
};
use wayland_server::{
    DisplayHandle,
    protocol::{
        wl_callback::WlCallback, wl_compositor::WlCompositor,
        wl_data_device_manager::WlDataDeviceManager, wl_region::WlRegion, wl_seat::WlSeat,
        wl_shm::WlShm, wl_subcompositor::WlSubcompositor,
    },
};

use self::{
    clipboard::Clipboard,
    popup::Popup,
    screens::Screen,
    seat::Seat,
    surface::{Change, Part, Region, Role, Surface},
    window::Toplevel,
};
pub use self::{
    screens::Shown,
    seat::{Look, Pointer},
    shm::Attached,
    surface::SurfaceId,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub surface: SurfaceId,
    pub area: Rect,
}

pub struct Shell {
    handle: DisplayHandle,
    surfaces: HashMap<SurfaceId, Surface>,
    regions: HashMap<WlRegion, Region>,
    toplevels: HashMap<WindowId, Toplevel>,
    positions: HashMap<XdgPositioner, Rules>,
    popups: Vec<Popup>,
    seat: Seat,
    clipboard: Clipboard,
    desktop: Desktop,
    screens: Vec<Screen>,
    forgotten: Vec<SurfaceId>,
    last_number: u64,
    last_serial: u32,
    is_stale: bool,
}

impl Shell {
    pub fn new(handle: DisplayHandle, keys: Keys) -> io::Result<Self> {
        const COMPOSITOR: u32 = 6;
        const SUBCOMPOSITOR: u32 = 1;
        const SHM: u32 = 1;
        const WINDOWS: u32 = 5;
        const SEAT: u32 = 8;
        const CLIPBOARD: u32 = 3;

        handle.create_global::<Self, WlCompositor, ()>(COMPOSITOR, ());
        handle.create_global::<Self, WlSubcompositor, ()>(SUBCOMPOSITOR, ());
        handle.create_global::<Self, WlShm, ()>(SHM, ());
        handle.create_global::<Self, XdgWmBase, ()>(WINDOWS, ());
        handle.create_global::<Self, WlSeat, ()>(SEAT, ());
        handle.create_global::<Self, WlDataDeviceManager, ()>(CLIPBOARD, ());

        Ok(Self {
            handle,
            surfaces: HashMap::new(),
            regions: HashMap::new(),
            toplevels: HashMap::new(),
            positions: HashMap::new(),
            popups: Vec::new(),
            seat: Seat::with(keys)?,
            clipboard: Clipboard::default(),
            desktop: Desktop::default(),
            screens: Vec::new(),
            forgotten: Vec::new(),
            last_number: 0,
            last_serial: 0,
            is_stale: false,
        })
    }

    pub fn was_stale(&mut self, at: Duration) -> bool {
        if self.is_stale {
            self.look_below_the_pointer(at.as_millis() as u32);
        }

        mem::take(&mut self.is_stale)
    }

    pub fn unread(&mut self) -> Vec<(SurfaceId, Attached)> {
        self.surfaces
            .iter_mut()
            .filter_map(|(id, surface)| Some((*id, surface.unread.take()?)))
            .collect()
    }

    pub fn forgotten(&mut self) -> Vec<SurfaceId> {
        mem::take(&mut self.forgotten)
    }

    pub fn callbacks(&mut self) -> Vec<WlCallback> {
        self.surfaces
            .values_mut()
            .flat_map(|surface| mem::take(&mut surface.callbacks))
            .collect()
    }

    pub fn placed(&self) -> Vec<Placed> {
        let home = self.home();
        let mut placed = Vec::new();

        for window in self.desktop.lowest_first() {
            let Some(toplevel) = self.toplevels.get(&window.id) else {
                continue;
            };
            let at = window.area(home, home).origin;

            self.place(
                toplevel.surface,
                shifted(at, toplevel.geometry),
                &mut placed,
            );

            for popup in self.popups.iter().filter(|popup| popup.is_shown) {
                if self.window_of(popup.surface) == Some(window.id)
                    && let Some(at) = self.origin_of(popup.surface)
                {
                    self.place(popup.surface, shifted(at, popup.geometry), &mut placed);
                }
            }
        }

        placed
    }

    pub fn size_of(&self, surface: SurfaceId) -> Option<Size> {
        self.surfaces.get(&surface)?.size()
    }

    fn place(&self, id: SurfaceId, origin: Point, placed: &mut Vec<Placed>) {
        let Some((surface, size)) = self
            .surfaces
            .get(&id)
            .and_then(|surface| Some((surface, surface.size()?)))
        else {
            return;
        };

        for part in &surface.stack {
            if *part == id {
                placed.push(Placed {
                    surface: id,
                    area: Rect { origin, size },
                });
            } else if let Some(Part { at, .. }) = self.surfaces.get(part).and_then(Surface::part) {
                let origin = Point {
                    x: origin.x.saturating_add(at.x),
                    y: origin.y.saturating_add(at.y),
                };

                self.place(*part, origin, placed);
            }
        }
    }

    fn home(&self) -> Rect {
        self.screens
            .first()
            .map_or_else(Rect::default, |screen| screen.area)
    }

    const fn next_number(&mut self) -> u64 {
        self.last_number += 1;
        self.last_number
    }

    const fn next_serial(&mut self) -> u32 {
        self.last_serial = self.last_serial.wrapping_add(1);
        self.last_serial
    }

    fn commit(&mut self, id: SurfaceId) {
        let waits = self.waits(id);
        let Some(surface) = self.surfaces.get_mut(&id) else {
            return;
        };
        let change = surface.next();

        surface.waiting.followed_by(change);

        if !waits {
            self.apply_what_waited(id);
        }
    }

    fn apply_what_waited(&mut self, id: SurfaceId) {
        let Some(surface) = self.surfaces.get_mut(&id) else {
            return;
        };
        let mut change: Change = mem::take(&mut surface.waiting);
        let geometry = change.geometry.take();
        let places = surface.take_on(change);
        let role = surface.role;
        let parts = surface.stack.clone();

        for (moved, to) in places {
            if let Some(Surface {
                role: Some(Role::Part(part)),
                ..
            }) = self.surfaces.get_mut(&moved)
            {
                part.at = to;
            }
        }

        for part in parts {
            let waited = self
                .surfaces
                .get(&part)
                .and_then(Surface::part)
                .is_some_and(|part| part.waits_for_its_parent);

            if part != id && waited {
                self.apply_what_waited(part);
            }
        }

        match role {
            Some(Role::Toplevel { window }) => {
                if let Some(toplevel) = self.toplevels.get_mut(&window) {
                    toplevel.geometry = geometry.or(toplevel.geometry);
                }

                self.settle(window);
                self.adjust_popups();
            }

            Some(Role::Popup) => {
                self.settle_popup(id, geometry);
                self.adjust_popups();
            }

            _ => {}
        }

        self.is_stale = true;
    }

    fn above(&self, id: SurfaceId) -> Vec<SurfaceId> {
        let mut above = Vec::new();
        let mut next = Some(id);

        while let Some(parent) = next
            .and_then(|id| self.surfaces.get(&id))
            .and_then(Surface::part)
            .and_then(|part| part.of)
        {
            above.push(parent);
            next = Some(parent);
        }

        above
    }

    fn waits(&self, id: SurfaceId) -> bool {
        let waits = |id: &SurfaceId| {
            self.surfaces
                .get(id)
                .and_then(Surface::part)
                .is_some_and(|part| part.of.is_some() && part.waits_for_its_parent)
        };

        waits(&id) || self.above(id).iter().any(waits)
    }

    fn take_out(&mut self, id: SurfaceId) {
        let parent = self
            .surfaces
            .get_mut(&id)
            .and_then(|surface| match &mut surface.role {
                Some(Role::Part(part)) => part.of.take(),
                _ => None,
            });

        if let Some(parent) = parent.and_then(|parent| self.surfaces.get_mut(&parent)) {
            parent.stack.retain(|part| *part != id);

            if let Some(stack) = &mut parent.pending.stack {
                stack.retain(|part| *part != id);
            }

            if let Some(stack) = &mut parent.waiting.stack {
                stack.retain(|part| *part != id);
            }

            self.is_stale = true;
        }
    }

    fn forget(&mut self, id: SurfaceId) {
        self.take_out(id);
        let Some(surface) = self.surfaces.remove(&id) else {
            return;
        };

        self.close_popup(id);
        self.dismiss_those_of(id);

        if let Some(Role::Toplevel { window }) = surface.role
            && self.desktop.close(window).is_some()
        {
            self.tell_windows();
        }

        for part in surface.stack {
            if let Some(Surface {
                role: Some(Role::Part(part)),
                ..
            }) = self.surfaces.get_mut(&part)
            {
                part.of = None;
            }
        }

        self.is_without(id);
        self.forgotten.push(id);
        self.is_stale = true;
    }
}

fn shifted(at: Point, geometry: Option<Rect>) -> Point {
    let inset = geometry.unwrap_or_default().origin;

    Point {
        x: at.x.saturating_sub(inset.x),
        y: at.y.saturating_sub(inset.y),
    }
}

pub fn answer(callbacks: impl IntoIterator<Item = WlCallback>, at: Duration) {
    for callback in callbacks {
        callback.done(at.as_millis() as u32);
    }
}
