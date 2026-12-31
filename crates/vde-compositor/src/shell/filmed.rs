use vde_core::Rect;
use vde_protocol::server::{
    vde_film_frame_v1::{self, VdeFilmFrameV1},
    vde_film_frames_v1::{self, VdeFilmFramesV1},
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, backend::ClientId,
};

use super::{Shell, carried::Fade, offering::Audience};

const LASTS: u32 = 200;

#[derive(Debug)]
pub struct FilmFrame {
    raw: Option<VdeFilmFrameV1>,
    screen: String,
    part: Rect,
    fade: Fade,
}

impl Shell {
    pub fn frames_on(&self, screen: &str) -> Vec<(Rect, f32)> {
        if self.is_locked() {
            return Vec::new();
        }

        self.film_frames
            .iter()
            .filter(|frame| frame.screen == screen)
            .map(|frame| (frame.part, frame.fade.at(self.now)))
            .collect()
    }

    pub(super) fn is_a_film_frame_on(&self, screen: &str) -> bool {
        self.film_frames.iter().any(|frame| frame.screen == screen)
    }

    pub(super) fn is_a_film_frame_fading(&self) -> bool {
        self.film_frames
            .iter()
            .any(|frame| !frame.fade.is_over(self.now))
    }

    fn frame_what_is_filmed(&mut self, raw: VdeFilmFrameV1, screen: String, part: Rect) {
        self.film_frames.push(FilmFrame {
            raw: Some(raw),
            screen,
            part,
            fade: Fade {
                from: 0.0,
                to: 1.0,
                began: self.now,
                lasts: self.moving.lasts(LASTS),
            },
        });
        self.is_stale = true;
    }

    pub(super) fn forget_the_film_frames_once_unseen(&mut self) {
        let now = self.now;
        let before = self.film_frames.len();

        self.film_frames
            .retain(|frame| frame.raw.is_some() || !frame.fade.is_over(now));
        self.is_stale |= self.film_frames.len() != before;
    }
}

impl GlobalDispatch<VdeFilmFramesV1, Audience> for Shell {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<VdeFilmFramesV1>,
        _: &Audience,
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
    }

    fn can_view(client: Client, audience: &Audience) -> bool {
        audience.holds(&client)
    }
}

impl Dispatch<VdeFilmFramesV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        _: &VdeFilmFramesV1,
        request: vde_film_frames_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let vde_film_frames_v1::Request::GetFrame {
            id,
            screen,
            x,
            y,
            width,
            height,
        } = request
        {
            let made = data.init(id, ());

            shell.frame_what_is_filmed(made, screen, Rect::new(x, y, width, height));
        }
    }
}

impl Dispatch<VdeFilmFrameV1, ()> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &VdeFilmFrameV1,
        _: vde_film_frame_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &VdeFilmFrameV1, (): &()) {
        let now = shell.now;
        let lasts = shell.moving.lasts(LASTS);

        let gone = shell
            .film_frames
            .iter_mut()
            .find(|frame| frame.raw.as_ref() == Some(raw));

        if let Some(frame) = gone {
            frame.raw = None;
            frame.fade = Fade {
                from: frame.fade.at(now),
                to: 0.0,
                began: now,
                lasts,
            };
            shell.is_stale = true;
        }
    }
}
