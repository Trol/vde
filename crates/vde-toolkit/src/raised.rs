use std::time::Instant;

use vde_core::{Secret, Size};
use vde_render::{Framed, Renderer};
use vde_wayland::{Event, Files, Margins, Pointed, SCALE_ONE, Shown, Source, Spot};
use vde_widgets::{Measure, Rect, Stand, Tiles};

use crate::{
    app::App,
    error::Result,
    extent::Extent,
    face::{Face, Rise},
    mirror::{self, Mirror},
    stage::{Picture, Stage},
    touch::{Surface, Touch},
};

const AROUND: u32 = 32;

pub struct Raised {
    pub wire: vde_wayland::Window,
    pub stage: Stage,
    rise: Rise,
    spot: Spot,
    at: vde_core::Rect,
    scale: Option<u32>,
    mirror: Mirror,
    last_at: Option<(f64, f64)>,
}

impl Raised {
    pub fn over<A: App>(
        face: &mut Face<A>,
        rise: Rise,
        below: &vde_wayland::Window,
        format: u32,
        is_leftward: bool,
    ) -> Result<Self> {
        let spot = spot_of(
            &rise,
            face.extent.factor(),
            face.risen_factor(),
            face.extent.width,
            is_leftward,
        );
        let wire = below.popup(spot)?;
        let at = wire.put_at();
        let face_at = mirror_put_at(at, face.extent.width, is_leftward);

        face.is_put(within(face_at, face.risen_factor()));

        Ok(Self {
            stage: Stage::on(wire.canvas(), format),
            wire,
            rise,
            spot,
            at,
            scale: None,
            mirror: Mirror::for_window(is_leftward, 0.0),
            last_at: None,
        })
    }

    pub const fn is_of(&self, number: u64) -> bool {
        self.rise.number == number
    }

    pub fn scale_for(&self, extent: Extent) -> u32 {
        self.scale.unwrap_or(extent.scale)
    }

    pub fn factor(&self, extent: Extent) -> f32 {
        self.scale_for(extent) as f32 / SCALE_ONE as f32
    }

    fn face_at(&self, extent: Extent) -> vde_core::Rect {
        mirror_put_at(self.at, extent.width, self.mirror.is_leftward)
    }

    pub fn follow(
        &mut self,
        rise: Rise,
        window_factor: f32,
        risen_factor: f32,
        window_width: u32,
        is_leftward: bool,
    ) {
        self.mirror.is_leftward = is_leftward;

        let spot = spot_of(
            &rise,
            window_factor,
            risen_factor,
            window_width,
            is_leftward,
        );

        if spot != self.spot {
            self.wire.put_anew(spot);
            self.spot = spot;
        }

        self.rise = rise;
    }

    pub fn picture_extent(&self, extent: Extent) -> Extent {
        let (width, height) = (
            self.at.size.width.unsigned_abs(),
            self.at.size.height.unsigned_abs(),
        );

        Extent {
            width: width + 2 * AROUND,
            height: height + 2 * AROUND,
            scale: self.scale_for(extent),
            ..extent
        }
    }

    pub fn draw<A: App>(
        &mut self,
        face: &Face<A>,
        renderer: &Renderer,
        now: Instant,
        is_leftward: bool,
    ) -> Result<bool> {
        let (width, height) = (
            self.at.size.width.unsigned_abs(),
            self.at.size.height.unsigned_abs(),
        );
        let extent = self.picture_extent(face.extent);
        let size = Size {
            width: extent.pixels(extent.width) as i32,
            height: extent.pixels(extent.height) as i32,
        };
        let card = within(self.face_at(face.extent), extent.factor());
        let around = extent.pixels(AROUND) as f32;

        self.mirror.set(is_leftward, card.x, card.width);

        let turned = is_leftward.then(|| {
            let measure = renderer.letters().measure(extent.factor());

            self.mirror.shapes(&face.risen, &measure)
        });
        let shapes = turned.as_deref().unwrap_or(&face.risen);

        self.stage.draw(
            &Picture {
                shapes,
                tiles: &Tiles::NONE,
                from: (around - card.x, around - card.y),
                framed: Some(Framed::see_through(size)),
                size,
                stand: Stand {
                    size: (size.width as u32, size.height as u32),
                    scale: extent.factor(),
                },
                is_still: face.is_still,
                shown: Shown {
                    serial: None,
                    width,
                    height,
                    margins: Margins::all(AROUND),
                    grip: 0,
                    scale: extent.scale,
                    is_opaque: false,
                    blur_radius: None,
                },
            },
            renderer,
            &mut self.wire,
            now,
        )
    }

    pub fn hear<A: App>(
        &mut self,
        event: Event,
        face: &mut Face<A>,
        touch: &mut Touch,
        measure: impl FnOnce(f32) -> Measure,
        now: Instant,
    ) {
        match event {
            Event::CloseAsked => face.close_what_is_raised(now),
            Event::Seen => self.stage.is_seen(),
            Event::Freed { buffer } => self.stage.was_freed(buffer),

            Event::Configured(configured) => {
                self.at = self.wire.put_at();
                self.stage.serial = Some(configured.serial);
                face.is_put(within(self.face_at(face.extent), self.factor(face.extent)));
                face.what_is_raised_needs_a_frame();
            }

            Event::Scaled(scale) => {
                self.scale = Some(scale);

                let factor = self.factor(face.extent);

                face.risen_scaled(scale, measure(factor));
                face.is_put(within(self.face_at(face.extent), factor));
            }

            Event::Key(event) => {
                let event = if self.mirror.is_leftward {
                    mirror::key_event(event, face.is_typing_text())
                } else {
                    event
                };

                face.typed(&event, now);
                drop(Secret::new(event.text));
            }

            Event::Held(held) => face.is_told_what_is_held(held, now),
            Event::Composing { text } => face.compose(text, now),

            Event::Committed { text } => {
                let text = Secret::new(text);

                face.insert(text.reveal(), now);
            }

            Event::Pointer(Pointed::Moved { x, y }) => {
                self.last_at = Some((x, y));

                let (x, y) = self.on_window(face.extent, x, y);

                face.point(Pointed::Moved { x, y }, now);
            }

            Event::Pointer(Pointed::Pressed { button, at }) => {
                if button == vde_wayland::PointerButton::Left
                    && let Some((x, y)) = self.last_at
                {
                    let factor = self.factor(face.extent);
                    let px =
                        ((x - f64::from(AROUND)) * f64::from(factor)) as f32 + self.mirror.origin;
                    let py = ((y - f64::from(AROUND)) * f64::from(factor)) as f32;

                    self.mirror.press_at(px, py);
                }

                face.point(Pointed::Pressed { button, at }, now);
            }

            Event::Pointer(Pointed::Released { button }) => {
                if button == vde_wayland::PointerButton::Left {
                    self.mirror.release();
                }

                face.point(Pointed::Released { button }, now);
            }

            Event::Pointer(pointed) => {
                let pointed = if self.mirror.is_leftward {
                    mirror::scrolled(pointed)
                } else {
                    pointed
                };

                face.point(pointed, now);
            }

            Event::Touch(touched) => {
                let extent = face.extent;
                let factor = self.factor(extent);

                touch.hear(
                    Surface::Popup,
                    touched,
                    face,
                    |x, y| self.on_window(extent, x, y),
                    factor,
                    now,
                );
            }

            Event::Offered { at } => {
                let at = at.map(|(x, y)| self.on_window(face.extent, x, y));
                let takes = face.hangs(at, now);

                self.wire.take_what_hangs(takes);
            }

            Event::Arrived(arrived) if matches!(arrived.from, Source::Pasted(_)) => {
                if arrived.files.is_empty() {
                    let text = Secret::new(arrived.text);

                    face.insert(text.reveal(), now);
                } else {
                    let files = Files {
                        paths: arrived.files,
                        are_cut: arrived.are_cut,
                    };

                    face.pasted(files, arrived.text, now);
                }
            }

            Event::Arrived(mut arrived) => {
                if let Source::Dropped { x, y } = arrived.from {
                    let (x, y) = self.on_window(face.extent, f64::from(x), f64::from(y));

                    arrived.from = Source::Dropped {
                        x: x.round() as i32,
                        y: y.round() as i32,
                    };
                }

                face.dropped(arrived, now);
            }

            Event::Presented { .. } | Event::Focused(_) | Event::Carried(_) | Event::Dragged(_) => {
            }
        }
    }

    pub fn on_window(&self, extent: Extent, x: f64, y: f64) -> (f64, f64) {
        let margins = extent.margins();
        let face_at = self.face_at(extent);

        let across = f64::from(face_at.origin.x) + f64::from(margins.left);
        let down = f64::from(face_at.origin.y) + f64::from(margins.top);
        let local_x = x - f64::from(AROUND);
        let local_y = y - f64::from(AROUND);

        let turned_x = if self.mirror.is_leftward {
            self.mirror.x_in(
                local_x,
                local_y,
                f64::from(self.at.size.width),
                self.factor(extent),
            )
        } else {
            local_x
        };

        (turned_x + across, local_y + down)
    }

    pub fn composing_rect(&self, at: Rect, extent: Extent) -> (i32, i32, i32, i32) {
        let factor = self.factor(extent);
        let card = within(self.face_at(extent), factor);
        let at = if self.mirror.is_leftward {
            self.mirror.compose_rect(at)
        } else {
            at
        };

        (
            ((at.x - card.x) / factor).round() as i32 + AROUND as i32,
            ((at.y - card.y) / factor).round() as i32 + AROUND as i32,
            (at.width / factor).ceil() as i32,
            (at.height / factor).ceil() as i32,
        )
    }

    pub fn composing_rect_on_window(&self, at: Rect, extent: Extent) -> (i32, i32, i32, i32) {
        let factor = self.factor(extent);
        let card = within(self.face_at(extent), factor);
        let margins = if self.mirror.is_leftward {
            mirror::margins(extent.margins())
        } else {
            extent.margins()
        };
        let at = if self.mirror.is_leftward {
            self.mirror.compose_rect(at)
        } else {
            at
        };

        (
            ((at.x - card.x) / factor).round() as i32 + self.at.origin.x + margins.left as i32,
            ((at.y - card.y) / factor).round() as i32 + self.at.origin.y + margins.top as i32,
            (at.width / factor).ceil() as i32,
            (at.height / factor).ceil() as i32,
        )
    }
}

fn mirror_put_at(at: vde_core::Rect, window_width: u32, is_leftward: bool) -> vde_core::Rect {
    if !is_leftward {
        return at;
    }

    vde_core::Rect::new(
        window_width as i32 - at.origin.x - at.size.width,
        at.origin.y,
        at.size.width,
        at.size.height,
    )
}

pub(crate) fn spot_of(
    rise: &Rise,
    window_factor: f32,
    risen_factor: f32,
    window_width: u32,
    is_leftward: bool,
) -> Spot {
    let logical = |rect: Rect| {
        let (left, top) = (
            (rect.x / window_factor).round(),
            (rect.y / window_factor).round(),
        );

        let rect = vde_core::Rect::new(
            left as i32,
            top as i32,
            ((rect.right() / window_factor).round() - left) as i32,
            ((rect.bottom() / window_factor).round() - top) as i32,
        );

        if is_leftward {
            vde_core::Rect::new(
                window_width as i32 - rect.origin.x - rect.size.width,
                rect.origin.y,
                rect.size.width,
                rect.size.height,
            )
        } else {
            rect
        }
    };
    let card = rise.card;

    Spot {
        beside: match (rise.beside, rise.at) {
            (Some((beside, _)), _) => logical(beside),

            (None, Some((x, y))) => {
                let x = (x / window_factor).round() as i32;
                let x = if is_leftward {
                    window_width as i32 - x
                } else {
                    x
                };

                vde_core::Rect::new(x, (y / window_factor).round() as i32, 1, 1)
            }

            (None, None) => vde_core::Rect::new(
                (card.x / risen_factor).round() as i32,
                (card.y / risen_factor).round() as i32,
                1,
                1,
            ),
        },
        toward: rise.beside.map(|(_, toward)| {
            if is_leftward {
                mirror::edge(toward)
            } else {
                toward
            }
        }),
        along: if is_leftward {
            mirror::along(rise.along)
        } else {
            rise.along
        },
        size: Size {
            width: (card.width / risen_factor).ceil() as i32,
            height: (card.height / risen_factor).ceil() as i32,
        },
        takes_the_keys: rise.takes_the_keys,
    }
}

fn within(at: vde_core::Rect, factor: f32) -> Rect {
    let pixels = |length: i32| length as f32 * factor;

    Rect::new(
        pixels(at.origin.x),
        pixels(at.origin.y),
        pixels(at.size.width),
        pixels(at.size.height),
    )
}

#[cfg(test)]
mod tests;
