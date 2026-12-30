use std::{
    collections::HashMap,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    time::Duration,
};

use vde_core::{Rect, Rgba, Scale, Size};
use vde_kms::{Crtc, Laid, Output, Picture, Pointing};
use vde_pace::Refresh;
use vde_render::{Canvas, Half, Picture as Drawn, Quad, Renderer, Scene};
use wayland_server::protocol::wl_callback::WlCallback;

use crate::{
    above::{Above, Next, Pointed},
    arrow,
    error::{Error, Result},
    rhythm::Rhythm,
    screen::Screen,
    shell::{Shown, answer},
};

pub struct Wishes {
    pub ground: Rgba,
    pub scales: HashMap<String, Scale>,
}

pub struct Monitor {
    pub rhythm: Rhythm,
    pub scale: Scale,
    pub arrow: Drawn,
    first: Picture,
    second: Picture,
    front: Half,
    ground: Rgba,
    fitting: Scale,
    model: Option<String>,
    period: Duration,
    waiting: Vec<WlCallback>,
    drawing: Option<OwnedFd>,
    above: Option<Above>,
    is_stale: bool,
    comes: bool,
    canvas: Canvas,
    output: Output,
}

impl Monitor {
    pub fn on(output: Output, renderer: &Renderer, wishes: &Wishes) -> Result<Self> {
        let screen = Screen::on(&output.connector).ok_or(Error::NoRefresh)?;
        let refresh = Refresh::fixed(screen.mode.period).ok_or(Error::NoRefresh)?;
        let size = output.size();
        let canvas = renderer.canvas(size, &output.modifiers, &screen.colours.display())?;
        let picture = |half| Ok::<_, Error>(output.picture(&canvas.exported(half)?)?);

        let scale = wishes
            .scales
            .get(&output.connector.name)
            .copied()
            .unwrap_or(screen.scale);
        let arrow = arrow_at(scale, renderer)?;

        let above =
            Above::on(&output, renderer, &screen.colours.display()).unwrap_or_else(|error| {
                tracing::warn!(
                    screen = output.connector.name,
                    error = &error as &dyn std::error::Error,
                    "the pointer is drawn with the rest"
                );
                None
            });

        Ok(Self {
            rhythm: Rhythm::new(refresh),
            scale,
            arrow,
            first: picture(Half::First)?,
            second: picture(Half::Second)?,
            front: Half::default(),
            ground: wishes.ground,
            fitting: screen.scale,
            model: screen.model,
            period: screen.mode.period,
            waiting: Vec::new(),
            drawing: None,
            above,
            is_stale: true,
            comes: false,
            canvas,
            output,
        })
    }

    pub fn heed(&mut self, wishes: &Wishes, renderer: &Renderer) -> Result<()> {
        let scale = wishes
            .scales
            .get(self.name())
            .copied()
            .unwrap_or(self.fitting);

        if scale != self.scale {
            self.arrow = arrow_at(scale, renderer)?;
            self.scale = scale;
        }

        self.ground = wishes.ground;
        self.has_changed();
        Ok(())
    }

    pub fn has_changed(&mut self) {
        self.is_stale = true;
        self.rhythm.has_changed();
    }

    pub const fn is_whole_without_the_pointer(&self, pointed: Option<&Pointed>) -> bool {
        match (&self.above, pointed) {
            (Some(_), None) => true,
            (Some(above), Some(pointed)) => above.has_room_for(pointed),
            (None, _) => false,
        }
    }

    pub const fn needs_the_whole(&self, pointed: Option<&Pointed>) -> bool {
        self.is_stale || !self.output.is_lit() || !self.is_whole_without_the_pointer(pointed)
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
            scale: self.scale,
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

    pub fn draw(
        &mut self,
        scene: Option<&Scene>,
        pointed: Option<&Pointed>,
        now: Duration,
    ) -> Result<()> {
        let is_above = self.is_whole_without_the_pointer(pointed);
        let is_told_anew = !self.output.is_lit();
        let next = match &mut self.above {
            Some(above) => Some(above.next(pointed.filter(|_| is_above), is_told_anew)?),
            None => None,
        };
        let has_moved = next.as_ref().is_some_and(Next::has_changed);

        if scene.is_none() && !has_moved {
            self.rhythm.had_nothing_to_show();
            return Ok(());
        }

        let back = self.front.other();
        let ready = match scene {
            Some(scene) => self.canvas.draw(scene, back)?,
            None => None,
        };
        let whole = scene.map(|_| Laid {
            picture: match back {
                Half::First => &self.first,
                Half::Second => &self.second,
            },
            ready: ready.as_ref().map(AsFd::as_fd),
        });
        let pointing = self
            .above
            .as_ref()
            .zip(next.as_ref())
            .map_or_else(Pointing::default, |(above, next)| above.pointing(next));

        match self.output.show(whole, pointing) {
            Ok(()) => {}

            Err(error) if has_moved && !error.is_for_want_of_the_screen() => {
                tracing::warn!(
                    screen = self.name(),
                    error = &error as &dyn std::error::Error,
                    "the pointer is drawn with the rest from now on"
                );
                self.above = None;
                self.is_stale = true;
                return Ok(());
            }

            Err(error) => return Err(error.into()),
        }

        if let (Some(above), Some(next)) = (&mut self.above, &next) {
            above.went_to(next);
        }

        self.comes = scene.is_some();
        self.is_stale &= !self.comes;
        self.rhythm.begins(now);
        self.drawing = ready;
        Ok(())
    }

    pub fn was_drawn(&mut self, now: Duration) {
        self.drawing = None;
        self.rhythm.was_drawn(now);
    }

    pub fn was_shown(&mut self, at: Duration) {
        if self.rhythm.was_shown(at) && std::mem::take(&mut self.comes) {
            self.front = self.front.other();
            answer(self.waiting.drain(..), at);
        }
    }

    pub fn was_taken_away(&mut self) {
        self.drawing = None;
        self.is_stale = true;
        self.comes = false;
        self.rhythm.was_taken_away();

        if let Some(above) = &mut self.above {
            above.was_taken_away();
        }

        self.output.was_taken_away();
    }
}

fn arrow_at(scale: Scale, renderer: &Renderer) -> Result<Drawn> {
    let shape = scale.area(Rect {
        size: arrow::SIZE,
        ..Rect::default()
    });
    let arrow = renderer.picture(shape.size, true)?;

    arrow.fill(shape.size.width as u32 * 4, |pixels| {
        arrow::drawn(pixels, scale);
        Ok(())
    })?;
    Ok(arrow)
}

impl Drop for Monitor {
    fn drop(&mut self) {
        answer(self.waiting.drain(..), Duration::ZERO);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use vde_core::Rgba;
    use vde_kms::{Card, cards};
    use vde_render::Renderer;

    use super::{Monitor, Wishes};

    #[test]
    #[ignore = "needs a GPU"]
    fn the_screens_here_take_the_pictures_drawn_for_them() {
        for path in cards().unwrap() {
            let card = Card::open(&path).unwrap();
            let renderer = Renderer::open(Some(card.number().unwrap())).unwrap();

            for output in card.outputs().unwrap() {
                let name = output.connector.name.clone();
                let wishes = Wishes {
                    ground: Rgba::opaque(0, 0, 0),
                    scales: HashMap::new(),
                };
                let monitor = Monitor::on(output, &renderer, &wishes);

                assert!(monitor.is_ok(), "{name}: {:?}", monitor.err());
            }
        }
    }
}
