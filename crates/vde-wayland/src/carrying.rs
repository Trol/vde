use std::{fs::File, io::Write, mem, os::fd::AsFd, process};

use rustix::fs::{MemfdFlags, memfd_create};
use vde_core::{Pixels, Size};
use wayland_client::{
    Proxy,
    protocol::{
        wl_buffer::WlBuffer,
        wl_data_source::WlDataSource,
        wl_shm::{Format, WlShm},
        wl_surface::{self, WlSurface},
    },
};
use wayland_protocols::xdg::{
    shell::client::xdg_toplevel::XdgToplevel,
    toplevel_drag::v1::client::xdg_toplevel_drag_v1::XdgToplevelDragV1,
};

use crate::Canvas;

const FINER: i32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carried {
    Taken,
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dragged {
    Over { x: f64, y: f64 },
    Left,
    Dropped,
}

#[derive(Clone, Debug)]
pub struct Carrier {
    pub(crate) source: WlDataSource,
    pub(crate) window: Option<XdgToplevelDragV1>,
}

#[derive(Clone, Debug)]
pub struct Hung {
    pub from: Carrier,
    pub at: (i32, i32),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct OfATab;

#[derive(Clone, Copy, Debug)]
pub(crate) struct OfACard;

#[derive(Debug)]
pub(crate) struct Seen {
    pub surface: WlSurface,
    buffer: WlBuffer,
    former: Option<WlBuffer>,
}

impl Carrier {
    pub fn moves_windows(&self) -> bool {
        self.window.is_some()
    }

    pub(crate) fn hang(&self, window: &XdgToplevel, at: (i32, i32)) {
        if let Some(carried) = &self.window {
            carried.attach(window, at.0, at.1);
        }
    }

    pub(crate) fn let_go(&self) {
        if let Some(carried) = &self.window {
            carried.destroy();
        }

        self.source.destroy();
    }
}

impl Seen {
    pub fn of(pixels: &Pixels, shm: &WlShm, canvas: &Canvas) -> Option<Self> {
        let buffer = Self::buffer_of(pixels, shm, canvas)?;

        Some(Self {
            surface: canvas.compositor.create_surface(&canvas.queue, ()),
            buffer,
            former: None,
        })
    }

    pub fn changes_to(&mut self, pixels: &Pixels, shm: &WlShm, canvas: &Canvas) -> bool {
        let Some(buffer) = Self::buffer_of(pixels, shm, canvas) else {
            return false;
        };
        let shown = mem::replace(&mut self.buffer, buffer);

        self.surface.attach(Some(&self.buffer), 0, 0);
        self.surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
        self.surface.commit();

        if let Some(former) = self.former.replace(shown) {
            former.destroy();
        }

        true
    }

    fn buffer_of(pixels: &Pixels, shm: &WlShm, canvas: &Canvas) -> Option<WlBuffer> {
        let Size { width, height } = pixels.size;

        if width % FINER != 0 || height % FINER != 0 {
            return None;
        }

        let bytes = as_seen_through(&pixels.bytes);
        let name = "vde-carried";
        let mut file = File::from(memfd_create(name, MemfdFlags::CLOEXEC).ok()?);

        file.write_all(&bytes).ok()?;

        let length = i32::try_from(bytes.len()).ok()?;
        let handle = &canvas.queue;

        let pool = shm.create_pool(file.as_fd(), length, handle, ());
        let buffer = pool.create_buffer(
            0,
            width,
            height,
            width * Pixels::BYTES_OF_ONE as i32,
            Format::Argb8888,
            handle,
            0,
        );

        pool.destroy();
        Some(buffer)
    }

    pub fn show_from(&self, (x, y): (i32, i32)) {
        self.surface.set_buffer_scale(FINER);

        if self.surface.version() >= wl_surface::REQ_OFFSET_SINCE {
            self.surface.offset(x, y);
            self.surface.attach(Some(&self.buffer), 0, 0);
        } else {
            self.surface.attach(Some(&self.buffer), x, y);
        }

        self.surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
        self.surface.commit();
    }
}

impl Drop for Seen {
    fn drop(&mut self) {
        self.surface.destroy();
        self.buffer.destroy();

        if let Some(former) = &self.former {
            former.destroy();
        }
    }
}

fn as_seen_through(bytes: &[u8]) -> Vec<u8> {
    bytes
        .as_chunks::<{ Pixels::BYTES_OF_ONE }>()
        .0
        .iter()
        .flat_map(|pixel| {
            let whole = u16::from(pixel[3]);
            let of = |part: u8| ((u16::from(part) * whole + 127) / 255) as u8;

            [of(pixel[0]), of(pixel[1]), of(pixel[2]), pixel[3]]
        })
        .collect()
}

pub(crate) fn kind_of_a_card() -> String {
    "application/x-vde-card".to_owned()
}

pub(crate) fn kind_of_a_tab() -> String {
    format!("application/x-vde-tab-{}", process::id())
}

#[cfg(test)]
mod tests {
    use super::as_seen_through;

    #[test]
    fn a_picture_that_is_carried_is_seen_through_where_it_was() {
        assert_eq!(
            as_seen_through(&[200, 100, 50, 255, 200, 100, 50, 0]),
            [200, 100, 50, 255, 0, 0, 0, 0]
        );
    }
}
