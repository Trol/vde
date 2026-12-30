use std::{
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    time::Duration,
};

use vde_core::{Rect, Rgba, Size};
use vde_kms::{Crtc, Output, Picture};
use vde_pace::Refresh;
use vde_render::{Canvas, Half, Quad, Renderer, Scene};
use wayland_server::protocol::wl_callback::WlCallback;

use crate::{
    error::{Error, Result},
    rhythm::Rhythm,
    screen::Screen,
    shell::{Shown, answer},
};

pub struct Monitor {
    pub rhythm: Rhythm,
    first: Picture,
    second: Picture,
    front: Half,
    ground: Rgba,
    model: Option<String>,
    period: Duration,
    waiting: Vec<WlCallback>,
    drawing: Option<OwnedFd>,
    canvas: Canvas,
    output: Output,
}

impl Monitor {
    pub fn on(output: Output, renderer: &Renderer, ground: Rgba) -> Result<Self> {
        let screen = Screen::on(&output.connector).ok_or(Error::NoRefresh)?;
        let refresh = Refresh::fixed(screen.mode.period).ok_or(Error::NoRefresh)?;
        let size = output.size();
        let canvas = renderer.canvas(size, &output.modifiers, &screen.colours.display())?;
        let picture = |half| Ok::<_, Error>(output.picture(&canvas.exported(half)?)?);

        Ok(Self {
            rhythm: Rhythm::new(refresh),
            first: picture(Half::First)?,
            second: picture(Half::Second)?,
            front: Half::default(),
            ground,
            model: screen.model,
            period: screen.mode.period,
            waiting: Vec::new(),
            drawing: None,
            canvas,
            output,
        })
    }

    pub const fn output(&self) -> &Output {
        &self.output
    }

    pub const fn crtc(&self) -> Crtc {
        self.output.crtc()
    }

    pub fn drawing(&self) -> Option<BorrowedFd<'_>> {
        self.drawing.as_ref().map(AsFd::as_fd)
    }

    pub fn name(&self) -> &str {
        &self.output.connector.name
    }

    pub fn shown(&self) -> Shown {
        Shown {
            name: self.name().to_owned(),
            model: self.model.clone(),
            size: self.output.size(),
            period: self.period,
        }
    }

    pub fn ground(&self) -> Scene {
        let Size { width, height } = self.output.size();
        let mut scene = Scene::default();

        scene.quad(Quad {
            area: Rect::new(0, 0, width, height),
            colour: self.ground,
            corner: 0,
        });
        scene
    }

    pub fn wait_with(&mut self, callbacks: Vec<WlCallback>) {
        self.waiting.extend(callbacks);
    }

    pub fn draw(&mut self, scene: &Scene, now: Duration) -> Result<()> {
        let back = self.front.other();
        let picture = match back {
            Half::First => &self.first,
            Half::Second => &self.second,
        };

        let ready = self.canvas.draw(scene, back)?;

        self.output.show(picture, ready.as_ref().map(AsFd::as_fd))?;
        self.rhythm.begins(now);
        self.drawing = ready;

        Ok(())
    }

    pub fn was_drawn(&mut self, now: Duration) {
        self.drawing = None;
        self.rhythm.was_drawn(now);
    }

    pub fn was_shown(&mut self, at: Duration) {
        if self.rhythm.was_shown(at) {
            self.front = self.front.other();
            answer(self.waiting.drain(..), at);
        }
    }

    pub fn was_taken_away(&mut self) {
        self.drawing = None;
        self.rhythm.was_taken_away();
        self.output.was_taken_away();
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        answer(self.waiting.drain(..), Duration::ZERO);
    }
}

#[cfg(test)]
mod tests {
    use vde_core::Rgba;
    use vde_kms::{Card, cards};
    use vde_render::Renderer;

    use super::Monitor;

    #[test]
    #[ignore = "needs a GPU"]
    fn the_screens_here_take_the_pictures_drawn_for_them() {
        for path in cards().unwrap() {
            let card = Card::open(&path).unwrap();
            let renderer = Renderer::open(Some(card.number().unwrap())).unwrap();

            for output in card.outputs().unwrap() {
                let name = output.connector.name.clone();
                let monitor = Monitor::on(output, &renderer, Rgba::opaque(0, 0, 0));

                assert!(monitor.is_ok(), "{name}: {:?}", monitor.err());
            }
        }
    }
}
