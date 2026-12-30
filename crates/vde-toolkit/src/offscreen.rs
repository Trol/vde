use std::time::Instant;

use vde_color::Display;
use vde_config::Settings;
use vde_core::{KeyEvent, Pixels, Size};
use vde_render::{Half, Renderer, Scene, Sketched};
use vde_widgets::{Entry, Measure, Moment, Mover, Shape, Stand};

use crate::{
    app::App,
    desk::{Desk, Wish},
    error::{Error, Result},
    face::Face,
    mirror::{self, Mirror},
    window::writing_of,
};

pub struct Offscreen<A: App> {
    face: Face<A>,
}

impl<A: App> Offscreen<A> {
    pub fn of(app: A, settings: &Settings, measure: Measure) -> Self {
        let mut face = Face::new(app, settings, Desk::default(), measure);

        face.is_still = true;
        face.fits(face.extent, None);
        face.is_settled(settings, Instant::now());
        face.settle(Instant::now());
        Self { face }
    }

    pub fn measure_of(renderer: &Renderer, settings: &Settings) -> Measure {
        renderer.letters().write_with(&writing_of(settings));
        renderer.letters().measure(1.0)
    }

    pub const fn app(&self) -> &A {
        &self.face.app
    }

    pub const fn app_mut(&mut self) -> &mut A {
        &mut self.face.app
    }

    pub fn says(&mut self, message: A::Message) {
        self.face.say(message, Instant::now());
        self.face.settle(Instant::now());
    }

    pub fn types(&mut self, event: &KeyEvent) {
        self.face.typed(event, Instant::now());
        self.face.settle(Instant::now());
    }

    pub fn offers(&mut self, menu: Vec<Vec<Entry<A::Message>>>) {
        self.face.desk.offer(menu);
        self.face.take_back(Instant::now());
        self.face.settle(Instant::now());
    }

    pub fn is_sized(&mut self, width: u32, height: u32) {
        let mut extent = self.face.extent;

        extent.width = width;
        extent.height = height;
        self.face.fits(extent, None);
        self.face.settle(Instant::now());
    }

    pub fn loses_the_keys(&mut self) {
        self.face.left_the_keys(Instant::now());
        self.face.settle(Instant::now());
    }

    pub fn is_asked_to_close(&mut self) {
        self.face.asks_to_close(Instant::now());
    }

    pub fn wishes(&mut self) -> Vec<Wish> {
        self.face.wishes()
    }

    pub fn shapes(&self) -> Vec<Shape> {
        if !mirror::is_leftward_now() {
            return self.face.shapes.clone();
        }

        Mirror::for_window(true, self.face.extent.window().width)
            .shapes(&self.face.shapes, &self.face.measure)
    }

    pub fn pictured(&mut self, renderer: &Renderer) -> Result<Pixels> {
        let window = self.face.extent.window();
        let size = Size {
            width: window.width as i32,
            height: window.height as i32,
        };
        let moment = Moment {
            now: Instant::now(),
            is_still: false,
            stand: Stand {
                size: (window.width as u32, window.height as u32),
                scale: 1.0,
            },
        };
        let shapes = self.shapes();
        let mut mover = Mover::default();

        mover.begin(&self.face.tiles(), moment);
        mover.place(shapes.iter(), moment);

        let modifiers = renderer.modifiers(size)?;
        let mut canvas = renderer.canvas(size, &modifiers, &Display::SRGB)?;
        let mut scene = Scene::default();

        scene.sketched(Sketched {
            shapes: mover.placed().to_vec(),
            from: (0.0, 0.0),
            scale: 1.0,
            stretched: (1.0, 1.0),
        });
        canvas.draw(&scene, Half::First)?;

        let bytes = canvas.pixels()?.ok_or(Error::NothingWasDrawn)?;

        Ok(Pixels { size, bytes })
    }
}
