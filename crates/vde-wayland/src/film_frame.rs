use vde_core::Rect;
use vde_protocol::client::{
    vde_film_frame_v1::VdeFilmFrameV1, vde_film_frames_v1::VdeFilmFramesV1,
};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, delegate_noop,
    protocol::wl_registry::{self, WlRegistry},
};

use crate::{
    Error, Result,
    hearing::{Globals, Offers, Queue},
};

#[derive(Debug)]
pub struct FilmFrame {
    queue: Queue<Nothing>,
    held: VdeFilmFrameV1,
}

#[derive(Debug)]
struct Nothing;

impl FilmFrame {
    pub fn around(screen: &str, part: Rect) -> Result<Self> {
        let Rect { origin, size } = part;

        Self::asked_for(|frames, handle| {
            frames.get_frame(
                screen.to_owned(),
                origin.x,
                origin.y,
                size.width,
                size.height,
                handle,
                (),
            )
        })
    }

    pub fn around_a_window(identifier: &str) -> Result<Self> {
        Self::asked_for(|frames, handle| {
            frames.get_frame_of_a_window(identifier.to_owned(), handle, ())
        })
    }

    fn asked_for(
        asks: impl FnOnce(&VdeFilmFramesV1, &QueueHandle<Nothing>) -> VdeFilmFrameV1,
    ) -> Result<Self> {
        let connection =
            Connection::connect_to_env().map_err(|source| Error::NoCompositor { source })?;
        let (globals, queue) = Globals::offered::<Nothing>(&connection)
            .map_err(|source| Error::NoRegistry { source })?;

        let frames: VdeFilmFramesV1 =
            globals
                .bind(&queue.handle(), 1..=1, ())
                .map_err(|_| Error::NotOffered {
                    interface: VdeFilmFramesV1::interface().name,
                })?;
        let held = asks(&frames, &queue.handle());

        frames.destroy();

        let _ = queue.flush();
        Ok(Self { queue, held })
    }
}

impl Drop for FilmFrame {
    fn drop(&mut self) {
        self.held.destroy();

        let _ = self.queue.flush();
    }
}

impl Dispatch<WlRegistry, Offers> for Nothing {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &Offers,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Nothing: VdeFilmFramesV1);
delegate_noop!(Nothing: VdeFilmFrameV1);
