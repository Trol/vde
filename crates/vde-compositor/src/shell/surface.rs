use std::{collections::VecDeque, mem};

use vde_core::{Point, Rect, Scale, Seen, Size, Turned};
use vde_wm::WindowId;
use wayland_protocols::{
    wp::{
        fractional_scale::v1::server::wp_fractional_scale_v1::WpFractionalScaleV1,
        linux_drm_syncobj::v1::server::wp_linux_drm_syncobj_surface_v1::WpLinuxDrmSyncobjSurfaceV1,
        viewporter::server::wp_viewport::{self, WpViewport},
    },
    xdg::shell::server::xdg_surface::XdgSurface,
};
use wayland_server::protocol::{wl_callback::WlCallback, wl_surface::WlSurface};

use super::{
    buffer::{Attached, Fence},
    timeline::Point as Reached,
};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct SurfaceId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Toplevel { window: WindowId },
    Popup,
    ShellPart,
    Pointer,
    Part(Part),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub of: Option<SurfaceId>,
    pub at: Point,
    pub waits_for_its_parent: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Region {
    pub steps: Vec<(bool, Rect)>,
}

impl Region {
    pub fn holds(&self, point: Point) -> bool {
        self.steps
            .iter()
            .rev()
            .find(|(_, area)| area.holds(point))
            .is_some_and(|(is_added, _)| *is_added)
    }
}

#[derive(Debug, Default)]
pub struct Change {
    pub attached: Option<Option<Attached>>,
    pub scale: Option<i32>,
    pub turned: Option<Turned>,
    pub source: Option<Option<[f64; 4]>>,
    pub destination: Option<Option<Size>>,
    pub geometry: Option<Rect>,
    pub callbacks: Vec<WlCallback>,
    pub stack: Option<Vec<SurfaceId>>,
    pub places: Vec<(SurfaceId, Point)>,
    pub touched: Option<Option<Region>>,
    pub acquire: Option<Reached>,
    pub release: Option<Reached>,
}

impl Change {
    pub fn followed_by(&mut self, mut later: Self) {
        if later.attached.is_some() {
            self.attached = later.attached;
        }

        self.scale = later.scale.or(self.scale);
        self.turned = later.turned.or(self.turned);
        self.source = later.source.or(self.source);
        self.destination = later.destination.or(self.destination);
        self.geometry = later.geometry.or(self.geometry);
        self.callbacks.append(&mut later.callbacks);
        self.stack = later.stack.or(self.stack.take());
        self.places.append(&mut later.places);
        self.touched = later.touched.or(self.touched.take());
    }
}

#[derive(Debug)]
pub struct Queued {
    pub number: u64,
    pub change: Change,
    pub fence: Option<Fence>,
}

#[derive(Debug)]
pub struct Surface {
    pub raw: WlSurface,
    pub role: Option<Role>,
    pub shell: Option<XdgSurface>,
    pub pending: Change,
    pub queued: VecDeque<Queued>,
    pub waiting: Change,
    pub timed: Option<WpLinuxDrmSyncobjSurfaceV1>,
    pub viewport: Option<WpViewport>,
    pub scaled: Option<WpFractionalScaleV1>,
    pub told_scale: Option<Scale>,
    pub on: Vec<String>,
    pub unread: Option<Attached>,
    pub callbacks: Vec<WlCallback>,
    pub stack: Vec<SurfaceId>,
    pixels: Option<Size>,
    scale: i32,
    turned: Turned,
    source: Option<[f64; 4]>,
    destination: Option<Size>,
    touched: Option<Region>,
}

impl Surface {
    pub fn new(id: SurfaceId, raw: WlSurface) -> Self {
        Self {
            raw,
            role: None,
            shell: None,
            pending: Change::default(),
            queued: VecDeque::new(),
            waiting: Change::default(),
            timed: None,
            viewport: None,
            scaled: None,
            told_scale: None,
            on: Vec::new(),
            unread: None,
            callbacks: Vec::new(),
            stack: vec![id],
            pixels: None,
            scale: 1,
            turned: Turned::default(),
            source: None,
            destination: None,
            touched: None,
        }
    }

    pub fn size(&self) -> Option<Size> {
        let whole = self.whole()?;
        let part = self.source.map_or(whole, |[_, _, width, height]| Size {
            width: width as i32,
            height: height as i32,
        });

        Some(self.destination.unwrap_or(part))
    }

    pub fn seen(&self) -> Option<Seen> {
        let Size { width, height } = self.whole()?;
        let (width, height) = (f64::from(width), f64::from(height));
        let [x, y, across, down] = self.source.unwrap_or([0.0, 0.0, width, height]);

        Some(Seen::part(
            self.turned,
            [x / width, y / height, across / width, down / height],
        ))
    }

    pub fn fault(&self) -> Option<(wp_viewport::Error, &'static str)> {
        let Size { width, height } = self.whole()?;
        let [x, y, across, down] = self.source?;

        if x + across > f64::from(width) || y + down > f64::from(height) {
            Some((
                wp_viewport::Error::OutOfBuffer,
                "the part is not within the picture",
            ))
        } else if self.destination.is_none() && (across.fract() > 0.0 || down.fract() > 0.0) {
            Some((
                wp_viewport::Error::BadSize,
                "a surface is no fraction of a pixel large",
            ))
        } else {
            None
        }
    }

    fn whole(&self) -> Option<Size> {
        let Size { width, height } = self.pixels?;
        let (width, height) = if self.turned.lies_on_its_side() {
            (height, width)
        } else {
            (width, height)
        };

        Some(Size {
            width: (width / self.scale).max(1),
            height: (height / self.scale).max(1),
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
            self.pixels = attached.as_ref().map(|attached| attached.buffer.size());
            self.unread = attached;
        }

        self.scale = change.scale.unwrap_or(self.scale);
        self.turned = change.turned.unwrap_or(self.turned);
        self.source = change.source.unwrap_or(self.source);
        self.destination = change.destination.unwrap_or(self.destination);
        self.callbacks.extend(change.callbacks);

        if let Some(stack) = change.stack {
            self.stack = stack;
        }

        if let Some(touched) = change.touched {
            self.touched = touched;
        }

        change.places
    }

    pub fn is_touched_at(&self, point: Point) -> bool {
        self.touched
            .as_ref()
            .is_none_or(|region| region.holds(point))
    }

    pub fn next(&mut self) -> Change {
        mem::take(&mut self.pending)
    }

    pub fn next_stack(&mut self) -> &mut Vec<SurfaceId> {
        let before = self.waiting.stack.as_ref().unwrap_or(&self.stack);

        self.pending.stack.get_or_insert_with(|| before.clone())
    }
}
