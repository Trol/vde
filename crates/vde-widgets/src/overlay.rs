mod menu;
mod message;
mod palette;
mod question;
mod rename;
mod search;

use std::ops::Range;

use vde_core::{Rgb, Secret};

pub use self::{
    menu::Menu,
    message::Message,
    palette::{Beside, Entry, Palette, Picked, Standing},
    question::{Answer, Question},
    rename::{Rename, Renamed},
    search::{Search, Searched},
};
use crate::{
    Chrome, Glider, Ink, Measure, Part, Rect, SecretField, Size, Sketch, TabId, TextField, Wear,
    mixed,
};

const PALETTE_TOP: f32 = 56.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub window: Rect,
    pub body: Rect,
    pub chrome: Rect,
    from: Option<Rect>,
    above: f32,
}

impl Room {
    pub fn within(chrome: Option<&Chrome>, window: Rect, body: Rect) -> Self {
        Self {
            window,
            body,
            chrome: chrome.map_or(Rect::default(), |chrome| chrome.whole),
            from: None,
            above: 0.0,
        }
    }

    #[must_use]
    pub const fn lowered(self, above: f32) -> Self {
        Self { above, ..self }
    }

    pub fn hung_from(self, chrome: Option<&Chrome>, tab: Option<TabId>) -> Self {
        let from = chrome.and_then(|chrome| {
            tab.and_then(|tab| chrome.tab_rect(tab))
                .or_else(|| chrome.part_rect(Part::Close))
        });

        Self { from, ..self }
    }

    pub(crate) fn hung_at(
        &self,
        (x, y): (f32, f32),
        (width, height): (f32, f32),
        at_its_tallest: f32,
        measure: &Measure,
    ) -> Rect {
        const FROM_THE_EDGE: f32 = 8.0;

        let edge = measure.of(FROM_THE_EDGE);
        let (right, bottom) = (self.window.width - edge, self.window.height - edge);

        let width = measure.of(width).min(right - edge).round();
        let below = measure.of(y);
        let above = below.min(bottom) - at_its_tallest;

        let top = if below + at_its_tallest <= bottom {
            below
        } else if above >= edge {
            above
        } else {
            bottom - at_its_tallest
        };

        Rect::new(
            measure.of(x).min(right - width).max(edge),
            top.max(edge),
            width,
            height,
        )
    }

    pub(crate) fn palette(&self, width: f32, height: f32, measure: &Measure) -> Rect {
        let width = measure
            .of(width)
            .min(self.window.width - measure.of(32.0))
            .round();

        Rect::new(
            ((self.window.width - width) / 2.0).round(),
            measure
                .of(PALETTE_TOP)
                .max(self.above)
                .min((self.window.height - height).max(0.0)),
            width,
            height,
        )
    }
}

pub(crate) fn behind_the_chosen(wear: &Wear) -> Rgb {
    const SHARE: f32 = 0.2;

    mixed(wear.raised, wear.accent, SHARE)
}

pub fn draw_field(
    field: &TextField,
    rect: Rect,
    unless_typed: &str,
    is_focused: bool,
    behind: Rgb,
    on: &mut Sketch<'_>,
) {
    let composing = if is_focused { on.composing } else { "" };

    draw_written(
        &field.text,
        field.cursor(),
        field.selected(),
        composing,
        rect,
        unless_typed,
        is_focused,
        behind,
        on,
    );
}

pub fn draw_secret_field(
    field: &SecretField,
    is_hidden: bool,
    rect: Rect,
    unless_typed: &str,
    is_focused: bool,
    behind: Rgb,
    on: &mut Sketch<'_>,
) {
    let composing = if is_focused { on.composing } else { "" };

    if is_hidden {
        let hidden = field.hidden();
        let masked: String = composing.chars().map(|_| '•').collect();

        draw_written(
            &hidden.text,
            hidden.cursor(),
            hidden.selected(),
            &masked,
            rect,
            unless_typed,
            is_focused,
            behind,
            on,
        );
    } else {
        draw_written(
            field.text().reveal(),
            field.cursor(),
            field.selected(),
            composing,
            rect,
            unless_typed,
            is_focused,
            behind,
            on,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_written(
    raw: &str,
    cursor: usize,
    selected: Option<Range<usize>>,
    composing: &str,
    rect: Rect,
    unless_typed: &str,
    is_focused: bool,
    behind: Rgb,
    on: &mut Sketch<'_>,
) {
    let island = on.island_within(rect);
    let wear = *on.wear;
    let letters = on.measure.plain;
    let y = letters.top_within(rect.y, rect.height);

    let caret = on.of(2.0).max(1.0);

    let before = &raw[..cursor];
    let after = &raw[cursor..];

    let joined = (!composing.is_empty()).then(|| {
        let mut joined = Secret::with_capacity(raw.len() + composing.len());

        joined.push_str(before);
        joined.push_str(composing);
        joined.push_str(after);
        joined
    });
    let text = joined.as_ref().map_or(raw, Secret::reveal);

    if text.is_empty() {
        let aside = 2.0 * caret;

        on.left(
            Rect {
                x: rect.x + aside,
                width: rect.width - aside,
                ..rect
            },
            unless_typed,
            Ink::of(wear.faint, behind),
        );
    }

    let composes_from = on.measure.width_of(before);
    let before = on.measure.width_of(&text[..before.len() + composing.len()]);
    let scrolled = (before + caret - rect.width).max(0.0);

    let outer = on.clip_within(rect);

    if is_focused
        && composing.is_empty()
        && let Some(selected) = selected
    {
        let above = on.of(3.0);
        let top = y + letters.baseline - letters.capital - above;
        let tall = letters.capital + 2.0 * above;
        let start = (rect.x + on.measure.width_of(&raw[..selected.start]) - scrolled).round();
        let end = (rect.x + on.measure.width_of(&raw[..selected.end]) - scrolled).round();

        on.fill(
            Rect::new(start, top, (end - start).max(0.0), tall),
            mixed(behind, wear.accent, 0.35),
            on.of(3.0),
        );
    }

    on.write(rect.x - scrolled, y, text, Ink::of(wear.text, behind));

    if is_focused {
        let above = on.of(3.0);
        let top = y + letters.baseline - letters.capital - above;
        let tall = letters.capital + 2.0 * above;
        let start = (rect.x + composes_from - scrolled).max(rect.x).round();
        let end = (rect.x + before - scrolled).round();

        on.typed_at = Some(Rect::new(start, top, caret, tall));
        on.fill(Rect::new(end, top, caret, tall), wear.accent_ink, 0.0);

        if !composing.is_empty() {
            let thin = on.thin();

            on.fill(
                Rect::new(start, top + tall - thin, end - start, thin),
                wear.accent_ink,
                0.0,
            );
        }
    }

    on.clip_to(outer);
    on.island_to(island);
}

pub fn cursor_at(field: &TextField, rect: Rect, x: f32, measure: &Measure) -> usize {
    cursor_at_text(&field.text, field.cursor(), rect, x, measure)
}

pub fn secret_cursor_at(
    field: &SecretField,
    is_hidden: bool,
    rect: Rect,
    x: f32,
    measure: &Measure,
) -> usize {
    if is_hidden {
        field.place_of_the_hidden(cursor_at(&field.hidden(), rect, x, measure))
    } else {
        cursor_at_text(field.text().reveal(), field.cursor(), rect, x, measure)
    }
}

fn cursor_at_text(text: &str, cursor: usize, rect: Rect, x: f32, measure: &Measure) -> usize {
    let caret = measure.of(2.0).max(1.0);
    let before = measure.width_of(&text[..cursor]);

    let scrolled = (before + caret - rect.width).max(0.0);
    let across = x - rect.x + scrolled;

    let start = measure.start_that_fits(Size::Plain, false, text, across.max(0.0));
    let after = text[start.len()..]
        .chars()
        .next()
        .map_or(start.len(), |letter| start.len() + letter.len_utf8());

    let passes_the_middle =
        2.0 * across > measure.width_of(start) + measure.width_of(&text[..after]);

    if passes_the_middle {
        after
    } else {
        start.len()
    }
}

fn draw_choice(
    rect: Rect,
    text: &str,
    is_the_deed: bool,
    is_chosen: bool,
    radius: f32,
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let (behind, colour) = if is_the_deed {
        (wear.accent, wear.on_accent)
    } else {
        (wear.lifted, wear.text)
    };

    on.fill(rect, behind, radius);
    on.middle(rect, text, Ink::of(colour, behind));

    if is_chosen {
        on.ring(Glider::Answer, rect, radius);
    }
}

#[cfg(test)]
pub mod tests {
    use super::{Room, cursor_at};
    use crate::{Chrome, ChromeLook, Measure, Rect, TabId, Tabs, TextField};

    pub const WINDOW: Rect = Rect::new(0.0, 0.0, 1000.0, 600.0);

    pub fn measure() -> Measure {
        Measure::like(1.0, 8.0, 17.0)
    }

    #[test]
    fn a_cursor_goes_to_the_edge_of_a_letter_nearest_to_the_press() {
        let field = TextField::with("abcd");
        let wide = Rect::new(10.0, 0.0, 200.0, 20.0);
        let narrow = Rect::new(10.0, 0.0, 18.0, 20.0);

        for (x, cursor) in [(0.0, 0), (13.0, 0), (15.0, 1), (27.0, 2), (150.0, 4)] {
            assert_eq!(cursor_at(&field, wide, x, &measure()), cursor, "{x}");
        }

        assert_eq!(cursor_at(&field, narrow, 11.0, &measure()), 2);
    }

    pub fn room(tabs: &Tabs, about: Option<TabId>) -> Room {
        let look = ChromeLook {
            can_maximize: true,
            can_minimize: true,
            ..ChromeLook::default()
        };
        let chrome = Chrome::laid_out(tabs, WINDOW, &measure(), look);
        Room::within(Some(&chrome), WINDOW, chrome.body).hung_from(Some(&chrome), about)
    }
}
