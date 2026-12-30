use super::{
    controls::draw_ring,
    fields::{Tick, Ticks},
    page::{Item, Page},
};
use crate::{Along, Glider, Icon, Ink, Measure, Rect, Sketch, named};

const CHIP: f32 = 24.0;
const ROW: f32 = 23.0;
const PARTING: f32 = 7.0;
const AROUND: f32 = 6.0;
const FROM_THE_VIEW: f32 = 12.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Preview<'a> {
    pub chips: Vec<Rect>,
    names: &'static [&'static str],
    card: Rect,
    rows: Vec<(Option<&'a Tick>, Rect)>,
}

impl<'a> Preview<'a> {
    pub fn beside(
        item: &Item,
        ticks: &'a Ticks,
        chip: usize,
        page: &Page,
        measure: &Measure,
    ) -> Option<Self> {
        let beside = item.beside;

        if beside.width == 0.0 || ticks.groups.is_empty() {
            return None;
        }

        let is_offered =
            |tick: &&Tick| tick.is_on && tick.shown_with.is_none_or(|with| with == chip);
        let mut shown = Vec::new();

        for group in &ticks.groups {
            let mut group = group
                .iter()
                .filter_map(|place| ticks.ticks.get(*place))
                .filter(is_offered)
                .peekable();

            if group.peek().is_some() && !shown.is_empty() {
                shown.push(None);
            }

            shown.extend(group.map(Some));
        }

        let row = measure.of(ROW).max(measure.small.height);
        let parting = measure.of(PARTING);

        let height_of = |line: &Option<&Tick>| if line.is_some() { row } else { parting };

        let around = measure.of(AROUND);
        let chip = measure.of(CHIP).max(measure.small.height);
        let under_the_chips = if ticks.chips.is_empty() {
            0.0
        } else {
            chip + measure.of(10.0)
        };
        let tall = shown.iter().map(height_of).sum::<f32>() + 2.0 * around;

        let top = (page.view.y + measure.of(FROM_THE_VIEW))
            .min(beside.bottom() - under_the_chips - tall)
            .max(beside.y)
            .round();
        let each = beside.width / ticks.chips.len().max(1) as f32;

        let chips = (0..ticks.chips.len())
            .map(|place| Rect::new(beside.x + each * place as f32, top, each, chip))
            .collect();

        let card = Rect::new(beside.x, top + under_the_chips, beside.width, tall);
        let inner = card.inset(around);

        let mut under = inner.y;

        let rows = shown
            .into_iter()
            .map(|line| {
                let rect = Rect {
                    y: under,
                    height: height_of(&line),
                    ..inner
                };

                under = rect.bottom();
                (line, rect)
            })
            .collect();

        Some(Self {
            chips,
            names: ticks.chips,
            card,
            rows,
        })
    }

    pub fn draw(&self, shown: usize, pointed: Option<usize>, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let radius = on.of(6.0);

        for (place, (name, rect)) in self.names.iter().zip(&self.chips).enumerate() {
            let is_shown = place == shown;
            let behind = if is_shown { wear.lifted } else { wear.ground };
            let colour = if is_shown || pointed == Some(place) {
                wear.text
            } else {
                wear.faint
            };

            if is_shown {
                on.gliding(
                    Glider::Of(named("chip")),
                    Along::Across,
                    *rect,
                    behind,
                    radius,
                );
            }

            on.middle(*rect, name, Ink::of(colour, behind).small());
        }

        on.fill(self.card, wear.raised, on.of(9.0));
        on.border(self.card, wear.line, on.of(9.0), on.thin());

        for (line, rect) in &self.rows {
            let Some(tick) = line else {
                on.fill(
                    rect.centered(rect.width - on.of(12.0), on.thin()),
                    wear.line,
                    0.0,
                );
                continue;
            };
            let icon = Rect {
                x: rect.x + on.of(8.0),
                width: on.of(12.0),
                ..*rect
            };
            let left = icon.right() + on.of(9.0);

            on.icon_within(icon, 12.0, tick.icon, wear.faint, wear.raised);
            on.left(
                Rect {
                    x: left,
                    width: (rect.right() - left).max(0.0),
                    ..*rect
                },
                tick.name,
                Ink::of(wear.text, wear.raised).small(),
            );
        }
    }
}

pub fn draw_a_tick(
    tick: &Tick,
    row: Rect,
    (is_focused, is_pointed): (bool, bool),
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let radius = on.of(6.0);
    let behind = if is_pointed { wear.raised } else { wear.ground };

    on.glow(("item", tick.key), row, behind, radius, is_pointed);

    let side = on.of(16.0);
    let mark = Rect {
        x: row.x + on.of(6.0),
        width: side,
        ..row
    }
    .centered(side, side);

    on.border(mark, wear.faint, on.of(4.0), on.thin());
    on.glow(
        ("tick", tick.key),
        mark,
        wear.accent,
        on.of(4.0),
        tick.is_on,
    );

    if tick.is_on {
        on.icon_within(mark, 11.0, Icon::Check, wear.on_accent, wear.accent);
    }

    let left = mark.right() + on.of(10.0);
    let within = Rect {
        x: left,
        width: (row.right() - on.of(8.0) - left).max(0.0),
        ..row
    };
    let taken = on.right(within, tick.about, Ink::of(wear.faint, behind).small()) + on.of(10.0);
    let colour = if tick.is_on { wear.text } else { wear.faint };

    on.left(
        Rect {
            width: (within.width - taken).max(0.0),
            ..within
        },
        tick.name,
        Ink::of(colour, behind),
    );

    if is_focused {
        draw_ring(row.inset(on.of(3.0)), on.of(4.0), on);
    }
}
