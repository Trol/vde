use std::{
    collections::{HashMap, HashSet},
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    rc::Rc,
    time::Duration,
};

use vde_color::Display;
use vde_config::Varies;
use vde_core::{Rect, Rgba, Scale, Size};
use vde_kms::{Crtc, Laid, Output, Picture, Pointing};
use vde_pace::Refresh;
use vde_render::{Canvas, Half, Quad, Renderer, Scene};

use crate::{
    above::{Above, Next, Pointed},
    error::{Error, Result},
    rhythm::Rhythm,
    screen::Screen,
    shapes::{Pointers, Shapes},
    shell::{Attached, Due, Shown},
};

pub struct Wishes {
    pub ground: Rgba,
    pub scales: HashMap<String, Scale>,
    pub pointer: Pointers,
    pub varies: HashMap<String, Varies>,
    pub uncorrected: HashSet<String>,
}

impl Wishes {
    fn display_on(&self, screen: &str, told: Display) -> Display {
        if self.uncorrected.contains(screen) {
            Display::SRGB
        } else {
            told
        }
    }

    fn varies_on(&self, screen: &str) -> Varies {
        self.varies.get(screen).copied().unwrap_or_default()
    }
}

enum Comes {
    Drawn,
    AsItIs(AsItIs),
}

#[derive(Clone)]
pub struct AsItIs {
    pub picture: Rc<Picture>,
    pub lender: Rc<Attached>,
}

pub enum Whole<'a> {
    Drawn(&'a Scene),
    AsItIs(AsItIs),
}

pub enum Course {
    Taken,
    Refused,
}

pub struct Monitor {
    pub rhythm: Rhythm,
    pub scale: Scale,
    pub shapes: Shapes,
    first: Picture,
    second: Picture,
    front: Half,
    ground: Rgba,
    fitting: Scale,
    model: Option<String>,
    period: Duration,
    fixed: Refresh,
    variable: Option<Refresh>,
    varies: Varies,
    is_filled: bool,
    varies_now: Option<bool>,
    waiting: Due,
    drawing: Option<OwnedFd>,
    above: Option<Above>,
    is_stale: bool,
    comes: Option<Comes>,
    shown: Option<AsItIs>,
    colours: Display,
    display: Display,
    canvas: Canvas,
    output: Output,
}

impl Monitor {
    pub fn on(output: Output, renderer: &Renderer, wishes: &Wishes) -> Result<Self> {
        let screen = Screen::on(&output.connector).ok_or(Error::NoRefresh)?;
        let refresh = Refresh::fixed(screen.mode.period).ok_or(Error::NoRefresh)?;
        let size = output.size();
        let display = wishes.display_on(&output.connector.name, screen.colours.display());
        let canvas = renderer.canvas(size, &output.modifiers, &display)?;
        let picture = |half| Ok::<_, Error>(output.picture(&canvas.exported(half)?)?);

        let scale = wishes
            .scales
            .get(&output.connector.name)
            .copied()
            .unwrap_or(screen.scale);
        let above = Above::on(&output, renderer, &display).unwrap_or_else(|error| {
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
            shapes: Shapes::of(&wishes.pointer, scale),
            first: picture(Half::First)?,
            second: picture(Half::Second)?,
            front: Half::default(),
            ground: wishes.ground,
            fitting: screen.scale,
            model: screen.model,
            period: screen.mode.period,
            fixed: refresh,
            variable: Some(screen.refresh).filter(|refresh| refresh.varies()),
            varies: wishes.varies_on(&output.connector.name),
            is_filled: false,
            varies_now: None,
            waiting: Due::default(),
            drawing: None,
            above,
            is_stale: true,
            comes: None,
            shown: None,
            colours: screen.colours.display(),
            display,
            canvas,
            output,
        })
    }

    pub fn heed(&mut self, wishes: &Wishes) {
        let scale = wishes
            .scales
            .get(self.name())
            .copied()
            .unwrap_or(self.fitting);

        self.shapes.heed(&wishes.pointer, scale);
        self.scale = scale;
        self.ground = wishes.ground;
        self.varies = wishes.varies_on(self.name());
        self.choose_a_refresh();
        self.correct_for(wishes.display_on(self.name(), self.colours));
        self.has_changed();
    }

    fn correct_for(&mut self, display: Display) {
        if self.display == display {
            return;
        }

        let corrected = self
            .canvas
            .corrects_for(&display)
            .map_err(Error::from)
            .and_then(|()| match &mut self.above {
                Some(above) => above.corrects_for(&display),
                None => Ok(()),
            });

        match corrected {
            Ok(()) => self.display = display,

            Err(error) => tracing::warn!(
                screen = self.name(),
                error = &error as &dyn std::error::Error,
                "the colours stay as they were"
            ),
        }
    }

    pub fn takes_pictures_as_they_are(&self) -> bool {
        self.display == Display::SRGB
    }

    pub fn is_filled(&mut self, is_filled: bool) {
        self.is_filled = is_filled;
        self.choose_a_refresh();
    }

    pub fn pointer_has_moved(&mut self) {
        if self.is_filled {
            self.rhythm.has_changed_a_little();
        } else {
            self.rhythm.has_changed();
        }
    }

    fn choose_a_refresh(&mut self) {
        let variable = self.variable.filter(|_| match self.varies {
            Varies::Always => true,
            Varies::WhenFilled => self.is_filled,
            Varies::Never => false,
        });

        self.rhythm.turns_to(variable.unwrap_or(self.fixed));

        if self.varies_now.replace(variable.is_some()) != Some(variable.is_some()) {
            self.output.varies(variable.is_some());
        }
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

    pub const fn period(&self) -> Duration {
        self.period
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

    pub fn wait_with(&mut self, due: Due) {
        self.waiting.join(due);
    }

    pub fn draw(
        &mut self,
        whole: Option<Whole<'_>>,
        pointed: Option<&Pointed>,
        now: Duration,
    ) -> Result<Course> {
        let is_above = self.is_whole_without_the_pointer(pointed);
        let is_told_anew = !self.output.is_lit();

        if is_told_anew {
            self.varies_now = None;
            self.choose_a_refresh();
        }

        let next = match &mut self.above {
            Some(above) => Some(above.next(pointed.filter(|_| is_above), is_told_anew)?),
            None => None,
        };
        let has_moved = next.as_ref().is_some_and(Next::has_changed);

        if whole.is_none() && !has_moved {
            self.rhythm.had_nothing_to_show();
            return Ok(Course::Taken);
        }

        let back = self.front.other();
        let ready = match &whole {
            Some(Whole::Drawn(scene)) => self.canvas.draw(scene, back)?,
            Some(Whole::AsItIs(_)) | None => None,
        };
        let laid = whole.as_ref().map(|whole| Laid {
            picture: match (whole, back) {
                (Whole::AsItIs(theirs), _) => &theirs.picture,
                (Whole::Drawn(_), Half::First) => &self.first,
                (Whole::Drawn(_), Half::Second) => &self.second,
            },
            ready: ready.as_ref().map(AsFd::as_fd),
        });
        let pointing = self
            .above
            .as_ref()
            .zip(next.as_ref())
            .map_or_else(Pointing::default, |(above, next)| above.pointing(next));

        match self.output.show(laid, pointing) {
            Ok(()) => {}

            Err(error)
                if matches!(whole, Some(Whole::AsItIs(_)))
                    && !error.is_for_want_of_the_screen() =>
            {
                return Ok(Course::Refused);
            }

            Err(error) if has_moved && !error.is_for_want_of_the_screen() => {
                tracing::warn!(
                    screen = self.name(),
                    error = &error as &dyn std::error::Error,
                    "the pointer is drawn with the rest from now on"
                );
                self.above = None;
                self.is_stale = true;
                return Ok(Course::Taken);
            }

            Err(error) if self.varies_now == Some(true) && !error.is_for_want_of_the_screen() => {
                tracing::warn!(
                    screen = self.name(),
                    error = &error as &dyn std::error::Error,
                    "the refresh stays fixed from now on"
                );
                self.variable = None;
                self.choose_a_refresh();
                self.has_changed();
                return Ok(Course::Taken);
            }

            Err(error) => return Err(error.into()),
        }

        if let (Some(above), Some(next)) = (&mut self.above, &next) {
            above.went_to(next);
        }

        self.comes = whole.map(|whole| match whole {
            Whole::Drawn(_) => Comes::Drawn,
            Whole::AsItIs(theirs) => Comes::AsItIs(theirs),
        });
        self.is_stale &= self.comes.is_none();
        self.rhythm.begins(now);
        self.drawing = ready;
        Ok(Course::Taken)
    }

    pub fn was_drawn(&mut self, now: Duration) {
        self.drawing = None;
        self.rhythm.was_drawn(now);
    }

    pub fn was_shown(&mut self, at: Duration) {
        if !self.rhythm.was_shown(at) {
            return;
        }

        self.shown = match self.comes.take() {
            None => return,

            Some(Comes::Drawn) => {
                if self.shown.is_some() {
                    tracing::debug!(screen = self.name(), "pictures are drawn again");
                }

                self.front = self.front.other();
                None
            }

            Some(Comes::AsItIs(theirs)) => {
                if self.shown.is_none() {
                    tracing::debug!(
                        screen = self.name(),
                        "a program's picture is shown as it is"
                    );
                }

                self.canvas.gives_back_what_was_lent();
                Some(theirs)
            }
        };
        self.waiting.was_shown(at, self.period);
    }

    pub fn darken(&mut self) -> Result<()> {
        self.output.darken()?;
        self.was_taken_away();
        Ok(())
    }

    pub fn was_taken_away(&mut self) {
        self.drawing = None;
        self.is_stale = true;
        self.comes = None;
        self.shown = None;
        self.rhythm.was_taken_away();

        if let Some(above) = &mut self.above {
            above.was_taken_away();
        }

        self.output.was_taken_away();
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.waiting.was_never_shown();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use vde_core::Rgba;
    use vde_kms::{Card, cards};
    use vde_render::Renderer;

    use super::{Monitor, Pointers, Wishes};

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
                    pointer: Pointers::wished_for(None, None),
                    varies: HashMap::new(),
                    uncorrected: HashSet::new(),
                };
                let monitor = Monitor::on(output, &renderer, &wishes);

                assert!(monitor.is_ok(), "{name}: {:?}", monitor.err());
            }
        }
    }
}
