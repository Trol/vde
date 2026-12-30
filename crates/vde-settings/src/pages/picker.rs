use std::{cell::RefCell, rc::Rc};

use vde_config::Settings;
use vde_core::{Picture, Pixels, Rgb, Size};
use vde_theme::Accent;
use vde_toolkit::{
    Drawn, Element, Leaf, Stroke,
    widgets::{Rect, Sketch},
};

use crate::{Message, sheet::field};

const WHITE: Rgb = Rgb::new(255, 255, 255);
const BLACK: Rgb = Rgb::new(0, 0, 0);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Hsv {
    hue: f32,
    strong: f32,
    bright: f32,
}

#[derive(Clone, Default)]
struct Painted(Rc<RefCell<Option<(Size, f32, Picture)>>>);

#[derive(Default)]
pub struct Own {
    colour: Hsv,
    typed: Option<String>,
    field: Painted,
    rainbow: Painted,
}

#[derive(Clone, Copy, Debug)]
pub enum Part {
    Field,
    Rainbow,
}

impl From<Hsv> for Rgb {
    fn from(
        Hsv {
            hue,
            strong,
            bright,
        }: Hsv,
    ) -> Self {
        let part = |place: f32| {
            let along = (place + hue * 6.0).rem_euclid(6.0);
            let share = (along - 3.0).abs() - 1.0;
            let whole = 1.0 + (share.clamp(0.0, 1.0) - 1.0) * strong;

            (whole * bright * 255.0).round() as u8
        };

        Self::new(part(0.0), part(4.0), part(2.0))
    }
}

impl From<Rgb> for Hsv {
    fn from(colour: Rgb) -> Self {
        let [red, green, blue] =
            [colour.red, colour.green, colour.blue].map(|part| f32::from(part) / 255.0);

        let bright = red.max(green).max(blue);
        let apart = bright - red.min(green).min(blue);

        let hue = if apart == 0.0 {
            0.0
        } else if bright == red {
            (green - blue) / apart
        } else if bright == green {
            (blue - red) / apart + 2.0
        } else {
            (red - green) / apart + 4.0
        };

        Self {
            hue: (hue / 6.0).rem_euclid(1.0),
            strong: if bright == 0.0 { 0.0 } else { apart / bright },
            bright,
        }
    }
}

impl Painted {
    fn of(&self, within: Rect, hue: f32, colour: impl Fn(f32, f32) -> Rgb) -> Picture {
        let size = Size {
            width: (within.width as i32).max(1),
            height: (within.height as i32).max(1),
        };
        let mut kept = self.0.borrow_mut();

        if let Some((known, of, picture)) = &*kept
            && *known == size
            && of.to_bits() == hue.to_bits()
        {
            return picture.clone();
        }

        let mut bytes =
            Vec::with_capacity(size.width as usize * size.height as usize * Pixels::BYTES_OF_ONE);
        let share = |at: i32, of: i32| at as f32 / (of - 1).max(1) as f32;

        for y in 0..size.height {
            for x in 0..size.width {
                let Rgb { red, green, blue } = colour(share(x, size.width), share(y, size.height));

                bytes.extend([blue, green, red, u8::MAX]);
            }
        }

        let picture = Picture::from(Pixels { size, bytes });

        *kept = Some((size, hue, picture.clone()));
        picture
    }
}

impl Own {
    pub fn open(&mut self, settings: &Settings) {
        self.take(settings.theme().accent);
        self.typed = None;
    }

    fn take(&mut self, colour: Rgb) {
        let hue = self.colour.hue;

        self.colour = colour.into();

        if self.colour.strong == 0.0 {
            self.colour.hue = hue;
        }
    }

    pub fn stroke(&mut self, part: Part, stroke: Stroke) -> bool {
        const LAST_HUE: f32 = 0.999;

        let (Stroke::Begins { across, down } | Stroke::Goes { across, down }) = stroke else {
            return false;
        };

        let (across, down) = (across.clamp(0.0, 1.0), down.clamp(0.0, 1.0));

        match part {
            Part::Rainbow => self.colour.hue = across * LAST_HUE,

            Part::Field => {
                self.colour.strong = across;
                self.colour.bright = 1.0 - down;
            }
        }

        self.typed = None;
        true
    }

    pub fn write(&mut self, text: String) -> bool {
        let whole = format!("#{}", text.trim().trim_start_matches('#'));
        let written = whole.parse::<Rgb>();
        let is_whole = written.is_ok();

        if let Ok(colour) = written {
            self.take(colour);
        }

        self.typed = Some(text);
        is_whole
    }

    pub fn accent(&self) -> Accent {
        Accent::Own(self.colour.into())
    }

    pub fn leaf(&self) -> Leaf<Message> {
        const WIDE: f32 = 316.0;
        const TALLEST: f32 = 380.0;
        const FIELD: f32 = 190.0;
        const RAINBOW: f32 = 22.0;
        const SWATCH: f32 = 28.0;

        let colour = self.colour;
        let (field_painted, rainbow_painted) = (self.field.clone(), self.rainbow.clone());
        let text = self
            .typed
            .clone()
            .unwrap_or_else(|| Rgb::from(colour).to_string());
        let drawn = |wide, tall, draw| Element::Drawn(Drawn { wide, tall, draw });

        Leaf {
            view: Element::column(vec![
                drawn(
                    None,
                    FIELD,
                    Rc::new(move |within, on| draw_the_field(colour, &field_painted, within, on)),
                )
                .stroked(|stroke| Message::OwnColour(Part::Field, stroke)),
                drawn(
                    None,
                    RAINBOW,
                    Rc::new(move |within, on| {
                        draw_the_rainbow(colour, &rainbow_painted, within, on);
                    }),
                )
                .stroked(|stroke| Message::OwnColour(Part::Rainbow, stroke)),
                Element::row(vec![
                    drawn(
                        Some(SWATCH),
                        SWATCH,
                        Rc::new(move |within, on| {
                            on.fill(within, colour.into(), within.width / 2.0);
                        }),
                    ),
                    Element::Typing(field("own colour", &text, "#c4a7e7", Message::WriteAColour)),
                ]),
            ]),
            wide: WIDE,
            tallest: TALLEST,
        }
    }
}

fn draw_the_field(colour: Hsv, painted: &Painted, within: Rect, on: &mut Sketch<'_>) {
    let picture = painted.of(within, colour.hue, |across, down| {
        Hsv {
            strong: across,
            bright: 1.0 - down,
            ..colour
        }
        .into()
    });
    let radius = on.of(9.0);

    on.picture(within, &picture);
    round_off(within, radius, on);
    draw_a_handle(
        (
            within.x + within.width * colour.strong,
            within.y + within.height * (1.0 - colour.bright),
        ),
        colour.into(),
        on,
    );
}

fn draw_the_rainbow(colour: Hsv, painted: &Painted, within: Rect, on: &mut Sketch<'_>) {
    const TALL: f32 = 12.0;

    let tall = on.of(TALL);
    let track = within.centered(within.width, tall);
    let lively = |hue| Hsv {
        hue,
        strong: 1.0,
        bright: 1.0,
    };

    let picture = painted.of(track, 0.0, |across, _| lively(across).into());

    on.picture(track, &picture);
    round_off(track, tall / 2.0, on);
    draw_a_handle(
        (
            track.x + track.width * colour.hue,
            track.y + track.height / 2.0,
        ),
        lively(colour.hue).into(),
        on,
    );
}

fn round_off(rect: Rect, radius: f32, on: &mut Sketch<'_>) {
    let around = (radius * 0.5).ceil();
    let ground = on.wear.ground;

    on.border(rect.inset(-around), ground, radius + around, around);
}

fn draw_a_handle((x, y): (f32, f32), colour: Rgb, on: &mut Sketch<'_>) {
    const SIDE: f32 = 20.0;
    const RING: f32 = 3.0;

    let (side, ring) = (on.of(SIDE), on.of(RING));
    let handle = Rect::new(x - side / 2.0, y - side / 2.0, side, side);
    let shade = handle.inset(-on.thin());

    on.faded(shade, BLACK, 0.35, shade.width / 2.0);
    on.fill(handle, WHITE, side / 2.0);

    let inner = handle.inset(ring);

    on.fill(inner, colour, inner.width / 2.0);
}

#[cfg(test)]
mod tests {
    use vde_config::Settings;
    use vde_core::Rgb;
    use vde_theme::Accent;
    use vde_toolkit::Stroke;

    use super::{Hsv, Own, Part};

    #[test]
    fn a_colour_comes_back_as_it_was() {
        for text in [
            "#000000", "#ffffff", "#ff0000", "#12ab34", "#c4a7e7", "#0b776c",
        ] {
            let colour: Rgb = text.parse().unwrap();

            assert_eq!(Rgb::from(Hsv::from(colour)).to_string(), text);
        }
    }

    #[test]
    fn a_colour_of_ones_own_is_pointed_at_or_written() {
        let mut own = Own::default();

        own.open(&Settings::default());

        assert!(own.write("12ab34".to_owned()));
        assert_eq!(own.accent(), "#12ab34".parse::<Accent>().unwrap());
        assert!(!own.write("#12".to_owned()));
        assert_eq!(own.accent(), "#12ab34".parse::<Accent>().unwrap());

        let to = |across, down| Stroke::Goes { across, down };

        assert!(own.stroke(Part::Rainbow, to(0.0, 0.0)));
        assert!(own.stroke(Part::Field, to(1.4, -0.2)));
        assert_eq!(own.accent(), "#ff0000".parse::<Accent>().unwrap());
        assert!(!own.stroke(Part::Field, Stroke::Ends));
    }

    #[test]
    fn a_grey_keeps_the_hue_that_was_pointed_at() {
        let mut own = Own::default();

        own.stroke(
            Part::Rainbow,
            Stroke::Goes {
                across: 0.5,
                down: 0.0,
            },
        );

        assert!(own.write("#808080".to_owned()));
        assert!((own.colour.hue - 0.5).abs() < 0.01);
    }
}
