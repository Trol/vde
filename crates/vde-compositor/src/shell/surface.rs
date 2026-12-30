use std::mem;

use vde_core::{Point, Rect, Size};
use vde_wm::WindowId;
use wayland_protocols::xdg::shell::server::xdg_surface::XdgSurface;
use wayland_server::protocol::{wl_callback::WlCallback, wl_surface::WlSurface};

use super::shm::Attached;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct SurfaceId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Toplevel { window: WindowId },
    Popup,
    Part(Part),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub of: Option<SurfaceId>,
    pub at: Point,
    pub waits_for_its_parent: bool,
}

#[derive(Debug, Default)]
pub struct Change {
    pub attached: Option<Option<Attached>>,
    pub scale: Option<i32>,
    pub geometry: Option<Rect>,
    pub callbacks: Vec<WlCallback>,
    pub stack: Option<Vec<SurfaceId>>,
    pub places: Vec<(SurfaceId, Point)>,
}

impl Change {
    pub fn followed_by(&mut self, mut later: Self) {
        if later.attached.is_some() {
            self.attached = later.attached;
        }

        self.scale = later.scale.or(self.scale);
        self.geometry = later.geometry.or(self.geometry);
        self.callbacks.append(&mut later.callbacks);
        self.stack = later.stack.or(self.stack.take());
        self.places.append(&mut later.places);
    }
}

#[derive(Debug)]
pub struct Surface {
    pub raw: WlSurface,
    pub role: Option<Role>,
    pub shell: Option<XdgSurface>,
    pub pending: Change,
    pub waiting: Change,
    pub unread: Option<Attached>,
    pub callbacks: Vec<WlCallback>,
    pub stack: Vec<SurfaceId>,
    pixels: Option<Size>,
    scale: i32,
}

impl Surface {
    pub fn new(id: SurfaceId, raw: WlSurface) -> Self {
        Self {
            raw,
            role: None,
            shell: None,
            pending: Change::default(),
            waiting: Change::default(),
            unread: None,
            callbacks: Vec::new(),
            stack: vec![id],
            pixels: None,
            scale: 1,
        }
    }

    pub fn size(&self) -> Option<Size> {
        self.pixels.map(|pixels| Size {
            width: (pixels.width / self.scale).max(1),
            height: (pixels.height / self.scale).max(1),
        })
    }

    pub const fn part(&self) -> Option<Part> {
        match self.role {
            Some(Role::Part(part)) => Some(part),
            _ => None,
        }
    }

    pub fn take_on(&mut self, change: Change) -> Vec<(SurfaceId, Point)> {
        if let Some(attached) = change.attached {
            self.pixels = attached.as_ref().map(|attached| attached.buffer.size);
            self.unread = attached;
        }

        self.scale = change.scale.unwrap_or(self.scale);
        self.callbacks.extend(change.callbacks);

        if let Some(stack) = change.stack {
            self.stack = stack;
        }

        change.places
    }

    pub fn next(&mut self) -> Change {
        mem::take(&mut self.pending)
    }

    pub fn next_stack(&mut self) -> &mut Vec<SurfaceId> {
        let before = self.waiting.stack.as_ref().unwrap_or(&self.stack);

        self.pending.stack.get_or_insert_with(|| before.clone())
    }
}
