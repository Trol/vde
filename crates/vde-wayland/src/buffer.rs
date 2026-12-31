use std::os::fd::AsFd;

use vde_core::{DmaBuf, Size};
use wayland_client::{QueueHandle, protocol::wl_buffer::WlBuffer};
use wayland_protocols::wp::linux_dmabuf::zv1::client::{
    zwp_linux_buffer_params_v1::Flags, zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
};

use crate::state::State;

#[derive(Debug)]
pub struct Buffer {
    pub number: u64,
    pub(crate) raw: WlBuffer,
    pub(crate) size: Size,
    pub(crate) is_linear_light: bool,
}

#[derive(Debug)]
pub(crate) struct Maker {
    pub from: ZwpLinuxDmabufV1,
    pub last: u64,
}

impl Buffer {
    #[must_use]
    pub fn in_linear_light(self) -> Self {
        let mut buffer = self;

        buffer.is_linear_light = true;
        buffer
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        self.raw.destroy();
    }
}

impl Maker {
    pub fn made(&mut self, drawn: &DmaBuf, queue: &QueueHandle<State>) -> Buffer {
        self.last += 1;

        let params = self.from.create_params(queue, ());

        for (at, plane) in (0..).zip(&drawn.planes) {
            params.add(
                drawn.memory.as_fd(),
                at,
                plane.offset,
                plane.stride,
                (drawn.modifier >> 32) as u32,
                drawn.modifier as u32,
            );
        }

        let raw = params.create_immed(
            drawn.size.width,
            drawn.size.height,
            drawn.format,
            Flags::empty(),
            queue,
            self.last,
        );

        params.destroy();

        Buffer {
            number: self.last,
            raw,
            size: drawn.size,
            is_linear_light: false,
        }
    }
}
