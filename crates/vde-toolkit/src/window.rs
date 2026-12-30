use std::{
    os::fd::{AsFd, OwnedFd},
    rc::Rc,
    time::{Duration, Instant},
};

use vde_render::{Framed, Renderer, Scene, Sketched};
use vde_wayland::{
    Canvas, Clipboard, Configured, Event, Margins, PointerButton, Shown, Source, Touched, is_ready,
};
use vde_widgets::{Moment, Mover, Stand};

use crate::{
    app::App,
    desk::{Desk, Wish},
    desktop::Desktop,
    error::Result,
    extent::Extent,
    face::Face,
    sheets::Sheets,
    touch::{Finger, Touch},
};

struct Drawing {
    at: usize,
    done: Option<OwnedFd>,
    extent: Extent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    ByItself,
    ByTheCompositor,
}

pub struct Window<A: App> {
    face: Face<A>,
    title: String,
    floating: (u32, u32),
    most: Option<(u32, u32)>,
    serial: Option<u32>,
    format: u32,
    awaits_a_frame: bool,
    ended: Option<Ended>,
    touch: Touch,
    is_dragging: bool,
    mover: Mover,
    moves_at: Option<Instant>,
    drawing: Option<Drawing>,
    sheets: Option<Sheets>,
    former: Vec<Sheets>,
    canvas: Canvas,
    desktop: Rc<Desktop>,
    wire: vde_wayland::Window,
    renderer: Rc<Renderer>,
}

impl<A: App> Window<A> {
    pub fn new(
        app: A,
        wire: vde_wayland::Window,
        renderer: Rc<Renderer>,
        desktop: Rc<Desktop>,
    ) -> Result<Self> {
        const LONGEST: Duration = Duration::from_millis(120);

        let least = app.least_size();

        wire.set_least_size(least.width.unsigned_abs(), least.height.unsigned_abs());

        desktop.wakes(wire.waker());

        let format = Sheets::format_for(&wire)?;
        let desk = Desk::woken_by(Some(wire.waker()));
        let mut face = Face::new(
            app,
            desktop.settings().appearance,
            desk,
            renderer.letters().measure(1.0),
        );
        let is_see_through = format == vde_core::DmaBuf::ARGB8888;
        let extent = Extent {
            is_see_through,
            ..face.extent
        };

        face.fits(extent, None);

        let mut window = Self {
            title: face.title(),
            floating: (extent.width, extent.height),
            most: None,
            face,
            serial: None,
            format,
            awaits_a_frame: false,
            ended: None,
            touch: Touch::default(),
            is_dragging: false,
            mover: Mover::default(),
            moves_at: None,
            drawing: None,
            sheets: None,
            former: Vec::new(),
            canvas: wire.canvas(),
            desktop,
            wire,
            renderer,
        };

        window.desktop.hear_all(LONGEST);
        window.do_as_the_desktop();
        Ok(window)
    }

    fn do_as_the_desktop(&mut self) {
        self.face
            .is_settled(&self.desktop.settings(), Instant::now());
        self.face.looks(self.desktop.looks(), Instant::now());
        self.face.is_still = self.desktop.is_still();
    }

    pub fn run(mut self) -> Result<Ended> {
        loop {
            if let Some(ended) = self.ended {
                return Ok(ended);
            }

            let now = Instant::now();

            self.face.go_on(now);
            self.do_what_is_wished();
            self.draw(now)?;
            self.show();

            let until = self.until(now);
            let done = self
                .drawing
                .as_ref()
                .and_then(|drawing| drawing.done.as_ref())
                .map(AsFd::as_fd);

            for event in self.wire.wait_for(until, done)? {
                self.hear(event, Instant::now());
            }

            let now = Instant::now();

            if let Some(finger) = self.touch.rested(now) {
                self.feel(finger, now);
            }

            if self.desktop.has_news() {
                self.do_as_the_desktop();
            }

            self.face.take_what_is_posted(now);
        }
    }

    const fn can_draw(&self) -> bool {
        self.serial.is_some() && !self.awaits_a_frame && self.drawing.is_none()
    }

    fn until(&self, now: Instant) -> Option<Instant> {
        let of_the_frame = self
            .face
            .until(now)
            .into_iter()
            .chain(self.moves_at)
            .filter(|until| *until > now || self.can_draw());

        of_the_frame.chain(self.touch.until()).min()
    }

    fn draw(&mut self, now: Instant) -> Result<()> {
        self.fit_the_page();

        let is_due = self.face.has_news() || self.moves_at.is_some_and(|at| at <= now);

        if !is_due || !self.can_draw() {
            return Ok(());
        }

        self.face.settle(now);

        let extent = self.face.extent;
        let size = extent.whole();

        if self
            .sheets
            .as_ref()
            .is_some_and(|sheets| sheets.size != size)
        {
            self.former.extend(self.sheets.take());
        }

        let sheets = match &mut self.sheets {
            Some(sheets) => sheets,
            None => self.sheets.insert(Sheets::new(
                &self.renderer,
                &mut self.wire,
                size,
                self.format,
            )?),
        };

        if !sheets.has_a_free_one() {
            return Ok(());
        }

        let window = extent.window();
        let moment = Moment {
            now,
            is_still: self.face.is_still,
            stand: Stand {
                size: (window.width as u32, window.height as u32),
                scale: extent.factor(),
            },
        };

        self.mover.begin(&self.face.tiles(), moment);
        self.moves_at = self.mover.place(self.face.shapes.iter(), moment);

        let mut scene = Scene::default();

        scene.framed = extent.is_see_through.then_some(Framed {
            window,
            corner: extent.radius(),
            shadow: extent.shadow(),
        });
        scene.sketched(Sketched {
            shapes: self.mover.placed().to_vec(),
            from: (window.x, window.y),
            scale: extent.factor(),
        });
        self.drawing = sheets
            .draw(&scene)?
            .map(|(at, done)| Drawing { at, done, extent });
        self.face.is_seen();
        self.place_the_composing();
        Ok(())
    }

    fn fit_the_page(&mut self) {
        let (Some((_, most)), Some(height)) = (self.most, self.face.height_of_the_page()) else {
            return;
        };
        let height = height.clamp(1, most.max(1));

        if height != self.face.extent.height {
            self.face.fits(
                Extent {
                    height,
                    ..self.face.extent
                },
                None,
            );
        }
    }

    fn place_the_composing(&self) {
        let window = self.face.extent.window();
        let factor = self.face.extent.factor();

        if let Some(at) = self.face.typed_at {
            let at = at.moved(window.x, window.y);

            self.wire.compose_at(
                (at.x / factor) as i32,
                (at.y / factor) as i32,
                (at.width / factor).ceil() as i32,
                (at.height / factor).ceil() as i32,
            );
        }
    }

    fn show(&mut self) {
        let is_done = |drawing: &mut Drawing| {
            drawing
                .done
                .as_ref()
                .is_none_or(|done| is_ready(done.as_fd()))
        };

        if let (Some(Drawing { at, extent, .. }), Some(sheets)) =
            (self.drawing.take_if(is_done), &self.sheets)
        {
            let margins = extent.margins();

            self.canvas.prepare(
                &Shown {
                    serial: self.serial,
                    width: extent.width,
                    height: extent.height,
                    margins,
                    grip: extent.grip(),
                    scale: extent.scale,
                    is_opaque: margins == Margins::default()
                        && extent.logical_radius() == 0
                        && !self.face.is_see_through(),
                    blur_radius: None,
                },
                false,
            );
            self.canvas.show(sheets.buffer(at));
            self.awaits_a_frame = true;
        }
    }

    fn hear(&mut self, event: Event, now: Instant) {
        match event {
            Event::CloseAsked => self.ended = Some(Ended::ByTheCompositor),
            Event::Seen => self.awaits_a_frame = false,
            Event::Configured(configured) => self.fit(configured),

            Event::Scaled(scale) => {
                let extent = Extent {
                    scale,
                    ..self.face.extent
                };
                let measure = self.renderer.letters().measure(extent.factor());

                self.face.fits(extent, Some(measure));
            }

            Event::Freed { buffer } => {
                for sheets in self.former.iter_mut().chain(&mut self.sheets) {
                    sheets.was_freed(buffer);
                }

                self.former.retain(|sheets| !sheets.are_all_free());
            }

            Event::Pointer(pointed) => {
                self.face.point(pointed, now);
                self.wire.point_with(self.face.shape());
            }

            Event::Touch(touched) => self.touched(touched, now),
            Event::Key(event) => self.face.typed(&event, now),
            Event::Composing { text } => self.face.compose(text),
            Event::Committed { text } => self.face.insert(&text, now),

            Event::Arrived(arrived) if matches!(arrived.from, Source::Pasted(_)) => {
                self.face.insert(&arrived.text, now);
            }

            _ => {}
        }

        self.do_what_is_wished();
    }

    fn fit(&mut self, configured: Configured) {
        let Configured {
            serial,
            width,
            height,
            states,
            can,
        } = configured;

        self.most = width.zip(height);

        let is_as_large_as_its_page = self.face.height_of_the_page().is_some();
        let extent = Extent {
            width: match width {
                Some(most) if is_as_large_as_its_page => most.min(self.floating.0),
                Some(width) => width,
                None => self.floating.0,
            },
            height: height.unwrap_or(self.floating.1),
            states,
            can,
            ..self.face.extent
        };

        if extent.is_floating() {
            self.floating = (extent.width, extent.height);
        }

        self.serial = Some(serial);
        self.face.fits(extent, None);
    }

    fn touched(&mut self, touched: Touched, now: Instant) {
        if let Some(finger) = self.touch.felt(touched, now) {
            self.feel(finger, now);
        }
    }

    fn feel(&mut self, finger: Finger, now: Instant) {
        match finger {
            Finger::Down { x, y, at } => {
                self.face.move_to(Some((x, y)), now);
                self.is_dragging = self.face.is_dragged_by_a_finger();

                if self.is_dragging {
                    self.face.press(PointerButton::Left, at, now);
                }
            }

            Finger::Moved { x, y, .. } if self.is_dragging => {
                self.face.move_to(Some((x, y)), now);
            }

            Finger::Moved { down, .. } => {
                let by = (-down * f64::from(self.face.extent.factor())) as f32;

                self.face.scroll(by, true, now);
                self.face.remember(by, now);
            }

            Finger::Tapped { x, y, at } => {
                self.face.move_to(Some((x, y)), now);

                if !std::mem::take(&mut self.is_dragging) {
                    self.face.press(PointerButton::Left, at, now);
                }

                self.face.release(PointerButton::Left, now);
                self.face.move_to(None, now);
            }

            Finger::Held { .. } if self.is_dragging => {}
            Finger::Held { .. } => self.face.press(PointerButton::Right, 0, now),

            Finger::Lifted | Finger::Cancelled => {
                if std::mem::take(&mut self.is_dragging) {
                    self.face.release(PointerButton::Left, now);
                } else {
                    self.face.let_it_coast(now);
                }
            }
        }
    }

    fn do_what_is_wished(&mut self) {
        let extent = self.face.extent;

        for wish in self.face.wishes() {
            match wish {
                Wish::Copy(text) => self.wire.copy(Clipboard::Clipboard, &text),
                Wish::Close => self.ended = Some(Ended::ByItself),
                Wish::Move => self.wire.start_moving(),
                Wish::Resize(sides) => self.wire.start_resizing(sides),
                Wish::Minimize => self.wire.minimize(),
                Wish::Maximize => self.wire.maximize(!extent.states.is_maximized),
                Wish::FillTheScreen(on) => self.wire.fill_the_screen(on),

                Wish::Paste => {
                    if let Some(text) = self.wire.paste(Clipboard::Clipboard) {
                        self.face.insert(&text, Instant::now());
                    }
                }

                Wish::ShowTheMenu => {
                    if let Some((x, y)) = self.face.pointed_in_the_window() {
                        self.wire.show_menu(x, y);
                    }
                }
            }
        }

        let title = self.face.title();

        if title != self.title {
            self.wire.set_title(&title);
            self.title = title;
        }
    }
}
