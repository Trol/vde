use vde_core::{DmaBuf, Point, Rect, Size};
use wayland_protocols_wlr::screencopy::v1::server::{
    zwlr_screencopy_frame_v1::{self, Flags, ZwlrScreencopyFrameV1},
    zwlr_screencopy_manager_v1::{self, ZwlrScreencopyManagerV1},
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
    backend::ClientId,
    protocol::{wl_output::WlOutput, wl_shm::Format},
};

use super::{
    Shell,
    buffer::Buffer,
    capture::{Asks, Source, buffer_of},
};

const DRAWN_SINCE: u32 = 3;
const BYTES_OF_A_PIXEL: u32 = 4;

#[derive(Debug)]
pub struct Older {
    pub frame: ZwlrScreencopyFrameV1,
    pub tells_what_changed: bool,
}

#[derive(Clone, Debug)]
pub struct Framed {
    screen: String,
    region: Rect,
    has_the_pointer: bool,
}

impl Older {
    pub fn was_taken(
        &self,
        (width, height): (i32, i32),
        (seconds_high, seconds_low, nanoseconds): (u32, u32, u32),
    ) {
        self.frame.flags(Flags::empty());

        if self.tells_what_changed {
            self.frame
                .damage(0, 0, width.unsigned_abs(), height.unsigned_abs());
        }

        self.frame.ready(seconds_high, seconds_low, nanoseconds);
    }
}

impl Shell {
    fn frame(
        &self,
        output: &WlOutput,
        region: Option<Rect>,
        has_the_pointer: bool,
    ) -> Option<Framed> {
        let name = output.data::<String>()?;
        let screen = self
            .screens
            .iter()
            .find(|screen| screen.shown.name == *name)?;
        let whole = Rect {
            size: screen.shown.size,
            ..Rect::default()
        };
        let region = region.map_or(whole, |region| {
            let wanted = screen.shown.scale.area(region);
            let left = wanted.origin.x.clamp(0, whole.size.width);
            let top = wanted.origin.y.clamp(0, whole.size.height);

            Rect {
                origin: Point { x: left, y: top },
                size: Size {
                    width: wanted.right().clamp(left, whole.size.width) - left,
                    height: wanted.bottom().clamp(top, whole.size.height) - top,
                },
            }
        });

        (!region.is_empty()).then(|| Framed {
            screen: name.clone(),
            region,
            has_the_pointer,
        })
    }

    fn offer_a_frame(&self, raw: &ZwlrScreencopyFrameV1, framed: Option<&Framed>) {
        let Some(framed) = framed else {
            raw.failed();
            return;
        };
        let Size { width, height } = framed.region.size;
        let (width, height) = (width.unsigned_abs(), height.unsigned_abs());

        raw.buffer(Format::Xrgb8888, width, height, width * BYTES_OF_A_PIXEL);

        if raw.version() >= DRAWN_SINCE {
            if self.can_draw_on(DmaBuf::XRGB8888) {
                raw.linux_dmabuf(DmaBuf::XRGB8888, width, height);
            }

            raw.buffer_done();
        }
    }
}

impl GlobalDispatch<ZwlrScreencopyManagerV1, ()> for Shell {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<ZwlrScreencopyManagerV1>,
        (): &(),
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
    }
}

impl Dispatch<ZwlrScreencopyManagerV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        _: &ZwlrScreencopyManagerV1,
        request: zwlr_screencopy_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let (frame, framed) = match request {
            zwlr_screencopy_manager_v1::Request::CaptureOutput {
                frame,
                overlay_cursor,
                output,
            } => (frame, shell.frame(&output, None, overlay_cursor != 0)),

            zwlr_screencopy_manager_v1::Request::CaptureOutputRegion {
                frame,
                overlay_cursor,
                output,
                x,
                y,
                width,
                height,
            } => (
                frame,
                shell.frame(
                    &output,
                    Some(Rect::new(x, y, width, height)),
                    overlay_cursor != 0,
                ),
            ),

            _ => return,
        };
        let made = data.init(frame, framed.clone());

        shell.offer_a_frame(&made, framed.as_ref());
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, Option<Framed>> for Shell {
    fn request(
        shell: &mut Self,
        client: &Client,
        raw: &ZwlrScreencopyFrameV1,
        request: zwlr_screencopy_frame_v1::Request,
        framed: &Option<Framed>,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let (buffer, tells_what_changed) = match request {
            zwlr_screencopy_frame_v1::Request::Copy { buffer } => (buffer, false),
            zwlr_screencopy_frame_v1::Request::CopyWithDamage { buffer } => (buffer, true),
            _ => return,
        };
        let Some(framed) = framed else {
            return;
        };
        let fits = |buffer: &Buffer| buffer.size() == framed.region.size;
        let Some(buffer) = buffer_of(&buffer).filter(fits) else {
            raw.post_error(
                zwlr_screencopy_frame_v1::Error::InvalidBuffer,
                "the buffer is not as large as was said",
            );
            return;
        };
        let seen = shell
            .captures
            .older_seen
            .iter()
            .find(|(known, _)| *known == client.id())
            .map(|(_, version)| *version)
            .filter(|_| tells_what_changed);

        shell.capture_later(
            Source::Screen(framed.screen.clone()),
            Some(framed.region),
            framed.has_the_pointer,
            seen,
            buffer,
            Asks::Older(Older {
                frame: raw.clone(),
                tells_what_changed,
            }),
        );
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &ZwlrScreencopyFrameV1, _: &Option<Framed>) {
        shell.forget_the_older(raw);
    }
}
