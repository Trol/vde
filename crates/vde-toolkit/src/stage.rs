use std::{
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    time::Instant,
};

use vde_core::Size;
use vde_render::{Depth, Framed, Renderer, Scene, Sketched};
use vde_wayland::{Canvas, Shown, is_ready};
use vde_widgets::{GrowsFrom, Moment, Mover, Shape, Stand, Tiles};

use crate::{error::Result, sheets::Sheets};

struct Drawing {
    at: usize,
    done: Option<OwnedFd>,
    shown: Shown,
}

pub struct Picture<'a> {
    pub shapes: &'a [Shape],
    pub tiles: &'a Tiles,
    pub from: (f32, f32),
    pub framed: Option<Framed>,
    pub size: Size,
    pub stand: Stand,
    pub grows_from: Option<GrowsFrom>,
    pub is_still: bool,
    pub only_fades: bool,
    pub pace: f32,
    pub shown: Shown,
}

pub struct Stage {
    pub serial: Option<u32>,
    pub moves_at: Option<Instant>,
    format: u32,
    awaits_a_frame: bool,
    mover: Mover,
    drawing: Option<Drawing>,
    sheets: Option<Sheets>,
    former: Vec<Sheets>,
    canvas: Canvas,
}

impl Stage {
    pub fn on(canvas: Canvas, format: u32) -> Self {
        Self {
            serial: None,
            moves_at: None,
            format,
            awaits_a_frame: false,
            mover: Mover::default(),
            drawing: None,
            sheets: None,
            former: Vec::new(),
            canvas,
        }
    }

    pub const fn can_draw(&self) -> bool {
        self.serial.is_some() && !self.awaits_a_frame && self.drawing.is_none()
    }

    pub fn forget_what_is_drawn(&mut self) {
        self.drawing = None;
        self.sheets = None;
        self.former.clear();
    }

    pub fn takes_input_at(&mut self, parts: Option<&[vde_core::Rect]>) {
        self.canvas.takes_input_at(parts.map(<[_]>::to_vec));
    }

    pub fn moves_by(&self, now: Instant) -> bool {
        self.moves_at.is_some_and(|at| at <= now)
    }

    pub fn done(&self) -> Option<BorrowedFd<'_>> {
        self.drawing.as_ref()?.done.as_ref().map(AsFd::as_fd)
    }

    pub const fn is_seen(&mut self) {
        self.awaits_a_frame = false;
    }

    pub fn was_freed(&mut self, buffer: u64) {
        for sheets in self.former.iter_mut().chain(&mut self.sheets) {
            sheets.was_freed(buffer);
        }

        self.former.retain(|sheets| !sheets.are_all_free());
    }

    pub fn draw(
        &mut self,
        picture: &Picture<'_>,
        renderer: &Renderer,
        wire: &mut vde_wayland::Window,
        now: Instant,
    ) -> Result<bool> {
        let &Picture {
            shapes,
            tiles,
            from,
            framed,
            size,
            stand,
            grows_from,
            is_still,
            only_fades,
            pace,
            shown,
        } = picture;

        let depth = depth_of(shapes, wire.shows_more_than_srgb());

        if self
            .sheets
            .as_ref()
            .is_some_and(|sheets| sheets.size != size || sheets.asked != depth)
        {
            self.former.extend(self.sheets.take());
        }

        let sheets = match &mut self.sheets {
            Some(sheets) => sheets,
            None => self
                .sheets
                .insert(Sheets::new(renderer, wire, size, self.format, depth)?),
        };

        if !sheets.has_a_free_one() {
            return Ok(false);
        }

        let moment = Moment {
            now,
            is_still,
            stand,
        };

        self.mover.goes_at(pace);
        self.mover.only_fades(only_fades);
        self.mover.grows_from(grows_from);
        self.mover.begin(tiles, moment);
        self.moves_at = self.mover.place(shapes.iter(), moment);

        let mut scene = Scene::default();

        scene.framed = framed;
        scene.sketched(Sketched {
            shapes: self.mover.placed().to_vec(),
            from,
            scale: stand.scale,
            stretched: (1.0, 1.0),
        });
        self.drawing = sheets
            .draw(&scene)?
            .map(|(at, done)| Drawing { at, done, shown });
        Ok(true)
    }

    pub fn show(&mut self) {
        let is_done = |drawing: &mut Drawing| {
            drawing
                .done
                .as_ref()
                .is_none_or(|done| is_ready(done.as_fd()))
        };

        if let (Some(Drawing { at, shown, .. }), Some(sheets)) =
            (self.drawing.take_if(is_done), &self.sheets)
        {
            self.canvas.prepare(
                &Shown {
                    serial: self.serial,
                    ..shown
                },
                false,
            );
            self.canvas
                .show_changed(sheets.buffer(at), sheets.changed());
            self.awaits_a_frame = true;
        }
    }
}

fn depth_of(shapes: &[Shape], shows_more_than_srgb: bool) -> Depth {
    let reaches_past_srgb = |shape: &Shape| matches!(shape, Shape::Picture { picture, .. } if picture.colours().is_some());

    if shows_more_than_srgb && shapes.iter().any(reaches_past_srgb) {
        Depth::Half
    } else {
        Depth::Eight
    }
}

#[cfg(test)]
mod tests {
    use vde_color::{Colours, Primaries, Signal};
    use vde_core::{Bytes, Picture, Pixels, Size};
    use vde_render::Depth;
    use vde_widgets::{Rect, Shape};

    use super::depth_of;

    fn shown(colours: Option<Colours>) -> Shape {
        let pixels = Pixels {
            size: Size {
                width: 1,
                height: 1,
            },
            bytes: Bytes::from(vec![0; 4]),
        };

        Shape::Picture {
            rect: Rect::new(0.0, 0.0, 1.0, 1.0),
            picture: Picture::written_in(pixels, colours),
            opacity: 1.0,
        }
    }

    #[test]
    fn a_window_is_in_half_floats_only_while_a_wide_picture_is_in_it_on_a_screen_that_shows_more() {
        let in_display_p3 = Colours {
            primaries: Primaries::DISPLAY_P3,
            signal: Signal::Srgb,
        };
        let wide = [shown(None), shown(Some(in_display_p3))];
        let usual = [shown(None)];

        assert_eq!(depth_of(&wide, true), Depth::Half);
        assert_eq!(depth_of(&wide, false), Depth::Eight);
        assert_eq!(depth_of(&usual, true), Depth::Eight);
        assert_eq!(depth_of(&[], true), Depth::Eight);
    }
}
