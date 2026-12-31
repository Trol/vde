use std::rc::Rc;

use vde_core::Rgb;
use vde_drives::Speed;
use vde_toolkit::{
    Area, BarButton, Button, Drawn, Element, Ground, Leads, Menus, Text, Tone, Wide,
    theme::Wear,
    widgets::{Entry, Icon, Ink, Rect, Size},
};

use crate::app::Message;

pub type View = Element<Message>;

pub fn text(text: impl Into<String>, size: Size, tone: Tone, is_bold: bool) -> View {
    Element::Text(Text {
        text: text.into(),
        size,
        tone,
        is_bold,
    })
}

pub fn small(words: impl Into<String>, tone: Tone) -> View {
    text(words, Size::Small, tone, false)
}

pub fn prose(text: impl Into<String>, size: Size, tone: Tone) -> View {
    Element::Prose(Text {
        text: text.into(),
        size,
        tone,
        is_bold: false,
    })
}

pub fn fill(key: impl Into<String>, inner: View) -> View {
    Area::of(key, inner).into()
}

pub fn snug(key: impl Into<String>, inner: View) -> View {
    Area {
        wide: Wide::Snug,
        ..Area::of(key, inner)
    }
    .into()
}

pub fn line() -> View {
    Element::Drawn(Drawn {
        wide: None,
        tall: 1.0,
        draw: Rc::new(|rect, on| {
            let line = on.wear.line;

            on.fill(rect, line, 0.0);
        }),
    })
}

pub fn card(key: impl Into<String>, rows: Vec<View>) -> View {
    let mut parted = Vec::with_capacity(rows.len() * 2);

    for (place, row) in rows.into_iter().enumerate() {
        if place > 0 {
            parted.push(line());
        }

        parted.push(row);
    }

    Area {
        ground: Ground::Card,
        ..Area::of(key, Element::stacked(parted))
    }
    .into()
}

pub fn row_of_a_card(key: impl Into<String>, least: f32, all: Vec<View>) -> View {
    Area {
        around: (14.0, 4.0),
        least,
        ..Area::of(key, Element::row(all))
    }
    .into()
}

pub fn button(sign: Option<Icon>, text: impl Into<String>, means: Option<Message>) -> View {
    Element::Button(Button {
        text: text.into(),
        icon: sign,
        is_main: false,
        means,
    })
}

pub fn main_button(sign: Option<Icon>, text: impl Into<String>, means: Option<Message>) -> View {
    Element::Button(Button {
        text: text.into(),
        icon: sign,
        is_main: true,
        means,
    })
}

pub fn dangerous(key: impl Into<String>, words: &str, means: Option<Message>) -> View {
    let tone = if means.is_some() {
        Tone::Danger
    } else {
        Tone::Faint
    };

    Area {
        ground: Ground::Button,
        wide: Wide::Snug,
        around: (12.0, 4.0),
        least: 28.0,
        means,
        ..Area::of(key, text(words, Size::Plain, tone, false))
    }
    .into()
}

pub fn more(told: &str, menu: Vec<Vec<Entry<Message>>>) -> View {
    let menu: Menus<Message> = Rc::new(move || menu.clone());

    Element::BarButton(BarButton {
        icon: Some(Icon::More),
        swatch: None,
        text: String::new(),
        is_chosen: false,
        is_main: false,
        is_small: false,
        leads: Leads::Nowhere,
        means: None,
        menu: Some(menu),
    })
    .told(told)
}

pub fn colour_of(tone: Tone, wear: &Wear) -> Rgb {
    match tone {
        Tone::Plain => wear.text,
        Tone::Faint => wear.faint,
        Tone::Accent => wear.accent_ink,
        Tone::Danger => wear.danger,
        Tone::Warning => wear.warning,
        Tone::Success => wear.success,
    }
}

pub fn icon(sign: Icon, side: f32, tone: Tone) -> View {
    Element::Drawn(Drawn {
        wide: Some(side),
        tall: side,
        draw: Rc::new(move |rect, on| {
            let (ink, behind) = (colour_of(tone, on.wear), on.wear.raised);

            on.icon_within(rect, side, sign, ink, behind);
        }),
    })
}

pub fn rail(wide: Option<f32>, share: f32, tone: Tone) -> View {
    const TALL: f32 = 4.0;

    Element::Drawn(Drawn {
        wide,
        tall: TALL,
        draw: Rc::new(move |rect, on| {
            let round = rect.height / 2.0;
            let (ground, ink) = (on.wear.line, colour_of(tone, on.wear));
            let full = (rect.width * share.clamp(0.0, 1.0)).max(rect.height);

            on.fill(rect, ground, round);
            on.fill(
                Rect {
                    width: full,
                    ..rect
                },
                ink,
                round,
            );
        }),
    })
}

pub fn graph(speed: &Speed) -> View {
    const TALL: f32 = 110.0;
    const RULES: usize = 4;

    let reads = speed.reads.clone();

    Element::Drawn(Drawn {
        wide: None,
        tall: TALL,
        draw: Rc::new(move |rect, on| {
            let (line, accent, thin) = (on.wear.line, on.wear.accent, on.thin());

            for rule in 0..=RULES {
                let y = rect.y + rect.height * rule as f32 / RULES as f32;

                on.fill(Rect::new(rect.x, y - thin, rect.width, thin), line, 0.0);
            }

            let highest = reads
                .iter()
                .map(|read| read.bytes_a_second)
                .fold(1.0, f64::max);
            let cap = on.of(2.0);

            for (place, read) in reads.iter().enumerate() {
                let next = reads.get(place + 1).map_or(1.0, |next| next.at);
                let (left, right) = (rect.width * read.at, rect.width * next);
                let tall = rect.height * (read.bytes_a_second / highest) as f32 * 0.94;

                let column = Rect::new(
                    rect.x + left,
                    rect.y + rect.height - tall,
                    (right - left).max(1.0),
                    tall,
                );

                on.faded(column, accent, 0.05, 0.0);
                on.fill(
                    Rect {
                        height: cap,
                        ..column
                    },
                    accent,
                    0.0,
                );
            }
        }),
    })
}

pub fn badge(sign: Icon, tone: Tone) -> View {
    const SIDE: f32 = 36.0;

    Element::Drawn(Drawn {
        wide: Some(SIDE),
        tall: SIDE,
        draw: Rc::new(move |rect, on| {
            let ink = colour_of(tone, on.wear);
            let round = on.of(8.0);

            on.faded(rect, ink, 0.06, round);
            on.icon_within(rect, 20.0, sign, ink, on.wear.raised);
        }),
    })
}

pub fn pair(name: &str, value: &str, tone: Tone) -> View {
    let said = format!("{name}: {value}");
    let (name, value) = (name.to_owned(), value.to_owned());

    Element::Drawn(Drawn {
        wide: None,
        tall: 34.0,
        draw: Rc::new(move |rect, on| {
            let within = Rect {
                x: rect.x + on.of(14.0),
                width: rect.width - on.of(28.0),
                ..rect
            };
            let (faint, ink, behind) = (on.wear.faint, colour_of(tone, on.wear), on.wear.raised);

            on.left(within, &name, Ink::of(faint, behind));
            on.right(within, &value, Ink::of(ink, behind).bold());
        }),
    })
    .spoken(said)
}
