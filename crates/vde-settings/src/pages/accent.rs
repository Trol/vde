use std::rc::Rc;

use vde_config::{Settings, Wallpaper};
use vde_core::Rgb;
use vde_theme::{Accent, Oklch};
use vde_toolkit::{
    Drawn, Drops, Element, Leaf, Setting, Stroke, Tone,
    widgets::{Rect, Sketch},
};

use crate::{
    Message, SettingsApp,
    sheet::{Change, Row, Sheet, field},
};

pub const OWN: &str = "own colour";

const LIGHTEST: f32 = 0.95;
const DARKEST: f32 = 0.3;
const LIVELIEST: f32 = 0.22;

#[derive(Clone, Debug, Default)]
pub struct Own {
    colour: Oklch,
    typed: Option<String>,
}

#[derive(Clone, Copy, Debug)]
pub enum Part {
    Field,
    Strip,
}

impl Own {
    pub fn open(&mut self, settings: &Settings) {
        self.colour = settings.theme().accent.into();
        self.typed = None;
    }

    fn rgb(&self) -> Rgb {
        self.colour.into()
    }

    pub fn stroke(&mut self, part: Part, stroke: Stroke) -> bool {
        let (Stroke::Begins { across, down } | Stroke::Goes { across, down }) = stroke else {
            return false;
        };
        let (across, down) = (across.clamp(0.0, 1.0), down.clamp(0.0, 1.0));

        match part {
            Part::Field => {
                self.colour.hue = across * 360.0;
                self.colour.light = LIGHTEST + (DARKEST - LIGHTEST) * down;

                if self.colour.is_grey() {
                    self.colour.chroma = LIVELIEST / 2.0;
                }
            }

            Part::Strip => self.colour.chroma = across * LIVELIEST,
        }

        self.typed = None;
        true
    }

    pub fn write(&mut self, text: String) -> bool {
        let whole = format!("#{}", text.trim().trim_start_matches('#'));
        let written = whole.parse::<Rgb>();
        let is_whole = written.is_ok();

        if let Ok(colour) = written {
            self.colour = colour.into();
        }

        self.typed = Some(text);
        is_whole
    }

    pub fn accent(&self) -> Accent {
        Accent::Own(self.rgb())
    }

    pub fn leaf(&self) -> Leaf<Message> {
        const WIDE: f32 = 320.0;
        const TALLEST: f32 = 360.0;
        const FIELD: f32 = 150.0;
        const STRIP: f32 = 22.0;

        let drawn = |tall, part: Part, draw: fn(Oklch, Rect, &mut Sketch<'_>)| {
            let colour = self.colour;

            Element::Drawn(Drawn {
                wide: None,
                tall,
                draw: Rc::new(move |within, on| draw(colour, within, on)),
            })
            .stroked(move |stroke| Message::OwnColour(part, stroke))
        };
        let text = self.typed.clone().unwrap_or_else(|| self.rgb().to_string());

        Leaf {
            view: Element::column(vec![
                Element::toned("Colour and brightness", Tone::Faint),
                drawn(FIELD, Part::Field, draw_the_field),
                Element::toned("Strength", Tone::Faint),
                drawn(STRIP, Part::Strip, draw_the_strip),
                Element::Typing(field("own colour", &text, "#c4a7e7", Message::WriteAColour)),
            ]),
            wide: WIDE,
            tallest: TALLEST,
        }
    }
}

fn draw_the_field(colour: Oklch, within: Rect, on: &mut Sketch<'_>) {
    const ACROSS: u8 = 48;
    const DOWN: u8 = 14;

    let chroma = colour.chroma.max(LIVELIEST / 3.0);

    for column in 0..ACROSS {
        for row in 0..DOWN {
            let share = |place: u8, of: u8| (f32::from(place) + 0.5) / f32::from(of);
            let shown = Oklch {
                light: LIGHTEST + (DARKEST - LIGHTEST) * share(row, DOWN),
                chroma,
                hue: share(column, ACROSS) * 360.0,
            };

            on.fill(
                cell(within, (column, ACROSS), (row, DOWN)),
                shown.into(),
                0.0,
            );
        }
    }

    draw_the_mark(
        within,
        (
            colour.hue / 360.0,
            (colour.light - LIGHTEST) / (DARKEST - LIGHTEST),
        ),
        colour.into(),
        on,
    );
}

fn draw_the_strip(colour: Oklch, within: Rect, on: &mut Sketch<'_>) {
    const ACROSS: u8 = 32;

    for column in 0..ACROSS {
        let shown = Oklch {
            chroma: LIVELIEST * (f32::from(column) + 0.5) / f32::from(ACROSS),
            ..colour
        };

        on.fill(cell(within, (column, ACROSS), (0, 1)), shown.into(), 0.0);
    }

    draw_the_mark(within, (colour.chroma / LIVELIEST, 0.5), colour.into(), on);
}

fn draw_the_mark(within: Rect, (across, down): (f32, f32), colour: Rgb, on: &mut Sketch<'_>) {
    const SIDE: f32 = 16.0;

    let side = on.of(SIDE);
    let thick = on.of(2.0);
    let wear = *on.wear;
    let at = |from: f32, length: f32, share: f32| {
        (from + length * share.clamp(0.0, 1.0) - side / 2.0)
            .clamp(from, from + length - side)
            .round()
    };
    let mark = Rect::new(
        at(within.x, within.width, across),
        at(within.y, within.height, down),
        side,
        side,
    );

    on.fill(mark.inset(-thick), wear.ground, side);
    on.fill(mark, colour, side / 2.0);
    on.border(mark.inset(-thick), wear.text, side, thick);
}

fn cell(within: Rect, (column, columns): (u8, u8), (row, rows): (u8, u8)) -> Rect {
    let edge = |from: f32, length: f32, place: u8, of: u8| {
        (from + length * f32::from(place) / f32::from(of)).round()
    };
    let (left, top) = (
        edge(within.x, within.width, column, columns),
        edge(within.y, within.height, row, rows),
    );

    Rect::new(
        left,
        top,
        edge(within.x, within.width, column + 1, columns) - left,
        edge(within.y, within.height, row + 1, rows) - top,
    )
}

pub fn rows(sheet: &mut Sheet, app: &SettingsApp) -> Vec<Row> {
    const NAME: &str = "Accent colour";
    const TAKEN: &str = "From the wallpaper";
    const FOLLOWS: &str = "A colour that goes with it, another when it changes";
    const ONES_OWN: &str = "A colour of your own";

    let accent = sheet.now(|settings| &mut settings.accent);
    let appearance = app.settings.appearance;
    let options = Accent::READY
        .iter()
        .map(|(_, ready)| (ready.seen_in(appearance, None), to(*ready).into()))
        .collect();
    let chosen = Accent::READY.iter().position(|(_, ready)| *ready == accent);
    let about = match (accent, chosen) {
        (_, Some(chosen)) => Accent::READY[chosen].0,
        (Accent::Wallpaper, None) => "As the wallpaper",
        (_, None) => "Your own",
    };
    let undo = (accent != Accent::default()).then(|| to(Accent::default()).into());
    let is_taken = accent == Accent::Wallpaper;
    let of_the_wallpaper = app.walls.accent(&app.settings.wallpaper);
    let taken = if is_taken {
        to(Accent::default())
    } else {
        Change::by(move |settings| {
            settings.accent = Accent::Wallpaper;
            settings.wallpaper.accent = of_the_wallpaper;
        })
    };
    let own = match accent {
        Accent::Own(colour) => colour.to_string(),
        _ => "Choose".to_owned(),
    };

    vec![
        Row::of(
            NAME,
            "accent",
            Element::setting(NAME, about, Setting::Colours { options, chosen }, undo),
        ),
        Row::of(
            TAKEN,
            "accent colour",
            Element::setting(
                TAKEN,
                FOLLOWS,
                Setting::Switch {
                    is_on: is_taken,
                    turned: taken.into(),
                },
                None,
            ),
        ),
        Row::of(
            ONES_OWN,
            "accent",
            Element::setting(
                ONES_OWN,
                "",
                Setting::Drops {
                    text: own,
                    drops: Drops::Leaf(OWN),
                },
                None,
            ),
        ),
    ]
}

fn to(accent: Accent) -> Change {
    Change::to(|settings: &mut Settings| &mut settings.accent, accent)
}

pub fn hung(wallpaper: Wallpaper) -> Change {
    Change::to(|settings: &mut Settings| &mut settings.wallpaper, wallpaper)
}

#[cfg(test)]
mod tests {
    use vde_config::Settings;
    use vde_theme::Accent;
    use vde_toolkit::Stroke;

    use super::{Own, Part};

    #[test]
    fn a_colour_of_ones_own_is_pointed_at_or_written() {
        let mut own = Own::default();

        own.open(&Settings::default());
        assert!(own.write("12ab34".to_owned()));
        assert_eq!(own.accent(), "#12ab34".parse::<Accent>().unwrap());
        assert!(!own.write("#12".to_owned()));
        assert_eq!(own.accent(), "#12ab34".parse::<Accent>().unwrap());

        let to = |across, down| Stroke::Goes { across, down };

        assert!(own.stroke(Part::Field, to(0.7, 0.2)));
        assert!((own.colour.hue - 252.0).abs() < 0.1);
        assert!(own.stroke(Part::Strip, to(0.0, 0.0)));
        assert!(own.colour.is_grey());
        assert!(!own.stroke(Part::Strip, Stroke::Ends));
    }
}
