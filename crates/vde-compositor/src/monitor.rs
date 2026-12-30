use std::{
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    time::Duration,
};

use vde_core::{Rect, Rgba};
use vde_kms::{Crtc, Output, Picture};
use vde_pace::Refresh;
use vde_render::{Canvas, Half, Quad, Renderer, Scene};

use crate::{
    error::{Error, Result},
    rhythm::Rhythm,
    screen::Screen,
};

pub struct Monitor {
    pub rhythm: Rhythm,
    first: Picture,
    second: Picture,
    front: Half,
    scene: Scene,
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

        let mut scene = Scene::default();

        scene.quad(Quad {
            area: Rect::new(0, 0, size.width, size.height),
            colour: ground,
            corner: 0,
        });

        Ok(Self {
            rhythm: Rhythm::new(refresh),
            first: picture(Half::First)?,
            second: picture(Half::Second)?,
            front: Half::default(),
            scene,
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

    pub fn draw(&mut self, now: Duration) -> Result<()> {
        let back = self.front.other();
        let picture = match back {
            Half::First => &self.first,
            Half::Second => &self.second,
        };

        let ready = self.canvas.draw(&self.scene, back)?;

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
        }
    }

    pub fn was_taken_away(&mut self) {
        self.drawing = None;
        self.rhythm.was_taken_away();
        self.output.was_taken_away();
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
