use std::time::Instant;

use vde_core::Size;
use vde_render::{Framed, Renderer};
use vde_wayland::{Event, Margins, Pointed, Shown, Spot};
use vde_widgets::{Rect, Seen, Stand, Tiles};

use crate::{
    app::App,
    error::Result,
    extent::Extent,
    face::{Face, Rise},
    stage::{Picture, Stage},
};

const AROUND: u32 = 32;

pub struct Raised {
    pub wire: vde_wayland::Window,
    pub stage: Stage,
    rise: Rise,
    at: vde_core::Rect,
}

impl Raised {
    pub fn over<A: App>(
        face: &mut Face<A>,
        rise: Rise,
        below: &vde_wayland::Window,
        format: u32,
    ) -> Result<Self> {
        let factor = face.extent.factor();
        let wire = below.popup(spot_of(&rise, factor))?;
        let at = wire.put_at();

        face.is_put(within(at, factor));

        Ok(Self {
            stage: Stage::on(wire.canvas(), format),
            wire,
            rise,
            at,
        })
    }

    pub const fn is_of(&self, number: u64) -> bool {
        self.rise.number == number
    }

    pub fn follow(&mut self, rise: Rise, factor: f32) {
        let has_another_size =
            (rise.card.width, rise.card.height) != (self.rise.card.width, self.rise.card.height);

        if has_another_size {
            self.wire.put_anew(spot_of(&rise, factor));
        }

        self.rise = rise;
    }

    pub fn draw<A: App>(
        &mut self,
        face: &Face<A>,
        renderer: &Renderer,
        now: Instant,
    ) -> Result<bool> {
        let nothing_else = Tiles {
            seen: Seen::Settings,
            panes: Vec::new(),
            filler: None,
            pulled: None,
            has_cards: false,
            is_held: false,
        };
        let (width, height) = (
            self.at.size.width.unsigned_abs(),
            self.at.size.height.unsigned_abs(),
        );

        let extent = Extent {
            width: width + 2 * AROUND,
            height: height + 2 * AROUND,
            ..face.extent
        };
        let size = Size {
            width: extent.pixels(extent.width) as i32,
            height: extent.pixels(extent.height) as i32,
        };
        let card = within(self.at, extent.factor());
        let around = extent.pixels(AROUND) as f32;

        self.stage.draw(
            &Picture {
                shapes: &face.risen,
                tiles: &nothing_else,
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

    pub fn hear<A: App>(&mut self, event: Event, face: &mut Face<A>, now: Instant) {
        match event {
            Event::CloseAsked => face.close_what_is_raised(now),
            Event::Seen => self.stage.is_seen(),
            Event::Freed { buffer } => self.stage.was_freed(buffer),
            Event::Key(event) => face.typed(&event, now),

            Event::Configured(configured) => {
                self.at = self.wire.put_at();
                self.stage.serial = Some(configured.serial);
                face.is_put(within(self.at, face.extent.factor()));
            }

            Event::Pointer(Pointed::Moved { x, y }) => {
                face.point(self.moved(face.extent, x, y), now);
            }

            Event::Pointer(pointed) => face.point(pointed, now),
            _ => {}
        }
    }

    fn moved(&self, extent: Extent, x: f64, y: f64) -> Pointed {
        let margins = extent.margins();
        let across = f64::from(self.at.origin.x) + f64::from(margins.left);
        let down = f64::from(self.at.origin.y) + f64::from(margins.top);

        Pointed::Moved {
            x: x - f64::from(AROUND) + across,
            y: y - f64::from(AROUND) + down,
        }
    }
}

fn spot_of(rise: &Rise, factor: f32) -> Spot {
    let logical = |rect: Rect| {
        let (left, top) = ((rect.x / factor).round(), (rect.y / factor).round());

        vde_core::Rect::new(
            left as i32,
            top as i32,
            ((rect.right() / factor).round() - left) as i32,
            ((rect.bottom() / factor).round() - top) as i32,
        )
    };
    let card = rise.card;

    Spot {
        beside: rise.beside.map_or_else(
            || vde_core::Rect::new((card.x / factor) as i32, (card.y / factor) as i32, 1, 1),
            |(beside, _)| logical(beside),
        ),
        toward: rise.beside.map(|(_, toward)| toward),
        size: Size {
            width: (card.width / factor).ceil() as i32,
            height: (card.height / factor).ceil() as i32,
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
