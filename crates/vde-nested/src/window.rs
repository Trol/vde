use std::{
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    time::Duration,
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    time::{ClockId, clock_gettime},
};
use vde_core::Size;
use wayland_client::{
    QueueHandle,
    protocol::{wl_buffer::WlBuffer, wl_surface::WlSurface},
};
use wayland_protocols::{
    wp::{
        fractional_scale::v1::client::wp_fractional_scale_v1::WpFractionalScaleV1,
        viewporter::client::wp_viewport::WpViewport,
    },
    xdg::{
        decoration::zv1::client::zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1,
        shell::client::{xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel},
    },
};

use crate::told::{Globals, Told};

pub const SCALE_ONE: u32 = 120;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Showing(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flip {
    pub crtc: Showing,
    pub at: Duration,
}

pub struct Held {
    pub buffer: WlBuffer,
    pub ready: Option<OwnedFd>,
    pub crtc: Showing,
}

pub struct Window {
    pub surface: WlSurface,
    pub shell: XdgSurface,
    pub toplevel: XdgToplevel,
    pub viewport: WpViewport,
    pub scaling: Option<WpFractionalScaleV1>,
    pub frame: Option<ZxdgToplevelDecorationV1>,
    pub size: Size,
    pub asked: Option<Size>,
    pub scale: u32,
    pub stretches: bool,
    pub is_configured: bool,
    pub waits: Option<Held>,
}

impl Held {
    pub fn is_drawn(&self) -> bool {
        self.ready.as_ref().is_none_or(is_reached)
    }

    pub fn awaits(&self) -> Option<BorrowedFd<'_>> {
        self.ready.as_ref().map(AsFd::as_fd)
    }
}

impl Window {
    pub fn seen_size(&self) -> Size {
        let seen = |side: i32| {
            (f64::from(side) * f64::from(SCALE_ONE) / f64::from(self.scale)).round() as i32
        };

        Size {
            width: seen(self.size.width).max(1),
            height: seen(self.size.height).max(1),
        }
    }

    pub fn is_given_room(&mut self) -> bool {
        let Some(asked) = self.asked.filter(|_| self.stretches) else {
            return false;
        };
        let drawn = |side: i32| {
            (f64::from(side) * f64::from(self.scale) / f64::from(SCALE_ONE)).round() as i32
        };

        let size = Size {
            width: drawn(asked.width),
            height: drawn(asked.height),
        };
        let has_changed = size != self.size;

        self.size = size;
        has_changed
    }

    pub fn keeps_its_size(&self) {
        if !self.stretches {
            let Size { width, height } = self.seen_size();

            self.toplevel.set_min_size(width, height);
            self.toplevel.set_max_size(width, height);
        }
    }

    pub fn shows(
        &self,
        buffer: &WlBuffer,
        crtc: Showing,
        globals: &Globals,
        told: &QueueHandle<Told>,
    ) {
        let Size { width, height } = self.seen_size();

        self.viewport.set_destination(width, height);
        self.surface.attach(Some(buffer), 0, 0);
        self.surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
        globals.presentation.feedback(&self.surface, told, crtc);
        self.surface.commit();
    }

    pub fn goes_dark(&self, globals: &Globals, told: &QueueHandle<Told>) {
        let Some(maker) = &globals.plain else {
            return;
        };
        let black = maker.create_u32_rgba_buffer(0, 0, 0, u32::MAX, told, ());

        self.surface.attach(Some(&black), 0, 0);
        self.surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
        self.surface.commit();
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        if let Some(frame) = &self.frame {
            frame.destroy();
        }

        if let Some(scaling) = &self.scaling {
            scaling.destroy();
        }

        self.viewport.destroy();
        self.toplevel.destroy();
        self.shell.destroy();
        self.surface.destroy();
    }
}

pub fn now() -> Duration {
    Duration::try_from(clock_gettime(ClockId::Monotonic)).unwrap_or_default()
}

fn is_reached(fence: &OwnedFd) -> bool {
    let mut polled = [PollFd::new(fence, PollFlags::IN)];

    poll(&mut polled, Some(&Timespec::default())).is_ok_and(|reached| reached > 0)
}
