use vde_core::Picture;
use vde_toolkit::widgets::{Measure, Rect, Size};
use vde_words::{common, spoken};

use crate::{
    history::{Deed, History, Part},
    kind::{Sort, What},
    words,
};

pub const WIDE: f32 = 340.0;
pub const TALLEST: f32 = 598.0;
pub const HEAD: f32 = 44.0;
pub const FOOT: f32 = 30.0;
pub const ROW: f32 = 33.0;
pub const PICTURE_ROW: f32 = 52.0;
pub const LARGE_PICTURE_ROW: f32 = 60.0;
pub const EMPTY_WIDE: f32 = 300.0;
pub const EMPTY_TALL: f32 = 190.0;
pub const PREVIEW_WIDE: f32 = 372.0;
pub const PREVIEW_HEAD: f32 = 34.0;
pub const PREVIEW_FOOT: f32 = 46.0;
pub const PREVIEW_LINE: f32 = 21.0;
pub const PREVIEW_AROUND: f32 = 12.0;
pub const EDITOR: f32 = 220.0;
const RULE: f32 = 9.0;
const UNDO: f32 = 47.0;
const UNDER_THE_ROWS: f32 = 5.0;
const SPARE: f32 = 50.0;
const PINNED_ROWS: f32 = 5.0;
const MOST_LINES: usize = 200;
const LONGEST_LINE: usize = 200;
const EDGE: f32 = 8.0;
const EDGE_OF_A_PANEL: f32 = 16.0;
const BETWEEN: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub row: usize,
    pub rect: Rect,
}

#[derive(Debug)]
pub struct Bar {
    pub rect: Rect,
    pub buttons: Vec<(Deed, Rect)>,
}

#[derive(Debug)]
pub enum Body {
    Words(Vec<String>),
    Code(Vec<String>),
    Names(Vec<String>),
    Picture(Picture),
    Colour,
    Editor,
}

#[derive(Debug)]
pub struct Preview {
    pub card: Rect,
    pub head: Rect,
    pub body: Rect,
    pub foot: Rect,
    pub content: Body,
    pub scrolled: f32,
    pub most: f32,
    pub paste: Rect,
    pub plain: Option<Rect>,
    pub close: Option<Rect>,
}

#[derive(Debug)]
pub struct Layout {
    pub card: Rect,
    pub field: Option<Rect>,
    pub sweep: Option<Rect>,
    pub recent_view: Rect,
    pub pinned_view: Rect,
    pub rows: Vec<Row>,
    pub rule: Option<Rect>,
    pub foot: Option<Rect>,
    pub undo: Option<(Rect, Rect)>,
    pub bar: Option<Bar>,
    pub preview: Option<Preview>,
    pub scrolled: f32,
    pub most: f32,
    pub pinned_scrolled: f32,
    pub pinned_most: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct EditorPlace {
    hangs_at: (i32, i32),
    opening: f32,
    tall: f32,
    row_middle: f32,
}

impl EditorPlace {
    pub fn of(history: &History) -> Self {
        let before: f32 = (0..history.chosen).map(|row| history.row_tall(row)).sum();

        Self {
            hangs_at: history.hangs_at,
            opening: history.opening,
            tall: history.wanted_tall(1.0),
            row_middle: HEAD + before - history.scrolled + history.row_tall(history.chosen) / 2.0,
        }
    }

    pub fn corner(&self, whole: Rect, measure: &Measure) -> (f32, f32) {
        let tall = fitting(self.tall, whole, measure);
        let card = hung(self.hangs_at, self.opening, (WIDE, tall), whole, measure);
        let panel = beside_the_card(
            card,
            card.y + measure.of(self.row_middle),
            preview_tall(EDITOR),
            whole,
            measure,
        );

        (panel.x, panel.y + measure.of(PREVIEW_HEAD + 1.0))
    }
}

impl History {
    pub fn is_empty_handed(&self) -> bool {
        self.kept.is_empty() && self.cleared.is_none()
    }

    pub fn row_tall(&self, row: usize) -> f32 {
        let is_pictured = |row: usize| self.at(row).is_some_and(|kept| kept.what.seen().is_some());

        if !is_pictured(row) {
            ROW
        } else if self.is_searching() && (0..self.count()).all(is_pictured) {
            LARGE_PICTURE_ROW
        } else {
            PICTURE_ROW
        }
    }

    pub fn unsought_tall(&self, scale: f32) -> f32 {
        if self.is_empty_handed() {
            return EMPTY_TALL;
        }

        let of = |at: usize| {
            let tall = if self.kept[at].what.seen().is_some() {
                PICTURE_ROW
            } else {
                ROW
            };

            whole_pixels(tall, scale) / scale
        };
        let recent: f32 = self.unpinned().map(of).sum();
        let pinned: f32 = self.pinned_in_order().into_iter().map(of).sum();
        let pinned = pinned.min(PINNED_ROWS * whole_pixels(ROW, scale) / scale);

        let rule = if recent > 0.0 && pinned > 0.0 {
            RULE
        } else {
            0.0
        };

        HEAD + recent + rule + pinned + FOOT
    }

    pub fn wanted_tall(&self, scale: f32) -> f32 {
        if self.cleared.is_some() && !self.is_searching() {
            let rows: f32 = (0..self.count())
                .map(|row| whole_pixels(self.row_tall(row), scale) / scale)
                .sum();

            HEAD + rows + SPARE + UNDO
        } else {
            self.unsought_tall(scale)
        }
    }

    fn placed(&self, whole: Rect, measure: &Measure) -> Rect {
        let wide = if self.is_empty_handed() {
            EMPTY_WIDE
        } else {
            WIDE
        };
        let tall = fitting(self.wanted_tall(measure.scale), whole, measure);

        hung(self.hangs_at, self.opening, (wide, tall), whole, measure)
    }

    pub fn laid(&self, whole: Rect, measure: &Measure) -> Layout {
        let of = |length: f32| measure.of(length).round();

        let card = self.placed(whole, measure);
        let nothing = Rect::new(card.x, card.y, 0.0, 0.0);

        let mut laid = Layout {
            card,
            field: None,
            sweep: None,
            recent_view: nothing,
            pinned_view: nothing,
            rows: Vec::new(),
            rule: None,
            foot: None,
            undo: None,
            bar: None,
            preview: None,
            scrolled: 0.0,
            most: 0.0,
            pinned_scrolled: 0.0,
            pinned_most: 0.0,
        };

        if self.is_empty_handed() {
            return laid;
        }

        let head = Rect::new(
            card.x + of(7.0),
            card.y + of(7.0),
            card.width - of(14.0),
            of(32.0),
        );

        laid.sweep = (self.field.text.is_empty() && self.can_be_swept()).then(|| {
            let wide = of(9.0 + 13.0 + 6.0 + 9.0)
                + measure.width_in(Size::Small, words::clear_all()).ceil();

            Rect::new(head.right() - wide, head.y, wide, head.height)
        });
        laid.field = Some(Rect {
            width: head.width - laid.sweep.map_or(0.0, |sweep| sweep.width + of(6.0)),
            ..head
        });

        let is_undoable = self.cleared.is_some() && !self.is_searching();

        laid.foot = (!is_undoable && (!self.is_searching() || self.note.is_some()))
            .then(|| Rect::new(card.x, card.bottom() - of(FOOT), card.width, of(FOOT)));
        laid.undo = is_undoable.then(|| {
            let strip = Rect::new(
                card.x + of(7.0),
                card.bottom() - of(47.0),
                card.width - of(14.0),
                of(40.0),
            );
            let wide = of(9.0 + 13.0 + 6.0 + 6.0 + 9.0 + 8.0)
                + measure.width_in(Size::Small, common::undo()).ceil()
                + measure.width_in(Size::Code, "Ctrl+Z").ceil();

            let button = Rect::new(
                strip.right() - of(6.0) - wide,
                strip.y + of(6.0),
                wide,
                of(28.0),
            );

            (strip, button)
        });

        let reserved = if laid.undo.is_some() {
            of(UNDO)
        } else if laid.foot.is_some() {
            of(FOOT)
        } else {
            of(UNDER_THE_ROWS)
        };
        let top = card.y + of(HEAD);

        let room = (card.bottom() - reserved - top).max(0.0);
        let tall_of = |row: usize| whole_pixels(self.row_tall(row), measure.scale);
        let recent: f32 = (0..self.recent.len()).map(tall_of).sum();
        let pinned: f32 = (self.recent.len()..self.count()).map(tall_of).sum();

        let rule = if recent > 0.0 && pinned > 0.0 {
            of(RULE)
        } else {
            0.0
        };
        let most_pinned = if recent > 0.0 {
            (PINNED_ROWS * whole_pixels(ROW, measure.scale)).min((room - rule - of(ROW)).max(0.0))
        } else {
            room
        };
        let pinned_shown = pinned.min(most_pinned);

        let recent_shown = recent.min((room - rule - pinned_shown).max(0.0));

        laid.recent_view = Rect::new(card.x + of(5.0), top, card.width - of(10.0), recent_shown);
        laid.rule = (rule > 0.0).then(|| {
            Rect::new(
                laid.recent_view.x + of(6.0),
                laid.recent_view.bottom() + of(4.0),
                laid.recent_view.width - of(12.0),
                of(1.0).max(1.0),
            )
        });
        laid.pinned_view = Rect {
            y: laid.recent_view.bottom() + rule,
            height: pinned_shown,
            ..laid.recent_view
        };
        laid.most = (recent - recent_shown).max(0.0) / measure.scale;
        laid.pinned_most = (pinned - pinned_shown).max(0.0) / measure.scale;
        laid.scrolled = self.scrolled.clamp(0.0, laid.most);
        laid.pinned_scrolled = self.pinned_scrolled.clamp(0.0, laid.pinned_most);

        for (rows, view, scrolled) in [
            (0..self.recent.len(), laid.recent_view, laid.scrolled),
            (
                self.recent.len()..self.count(),
                laid.pinned_view,
                laid.pinned_scrolled,
            ),
        ] {
            let mut y = view.y - of(scrolled);

            for row in rows {
                let rect = Rect::new(view.x, y, view.width, tall_of(row));

                y = rect.bottom();

                if rect.bottom() > view.y && rect.y < view.bottom() {
                    laid.rows.push(Row { row, rect });
                }
            }
        }

        let row_middle = laid
            .rows
            .iter()
            .find(|row| row.row == self.chosen)
            .map(|row| row.rect.y + row.rect.height / 2.0);

        if self.look.is_some() || self.edit.is_some() {
            laid.preview = self.preview_beside(card, row_middle, whole, measure);
        } else if self.bar.is_some()
            && let Some(row_middle) = row_middle
        {
            laid.bar = self.bar_beside(card, row_middle, whole, measure);
        }

        laid
    }

    fn bar_beside(
        &self,
        card: Rect,
        row_middle: f32,
        whole: Rect,
        measure: &Measure,
    ) -> Option<Bar> {
        let of = |length: f32| measure.of(length).round();

        let deeds = self.deeds(self.chosen);

        if deeds.is_empty() {
            return None;
        }

        let wide = of(6.0) + of(32.0) * deeds.len() as f32;
        let tall = of(38.0);
        let x = if card.right() + of(BETWEEN) + wide <= whole.right() - of(EDGE) {
            card.right() + of(BETWEEN)
        } else {
            card.x - of(BETWEEN) - wide
        };

        let rect = Rect::new(
            x,
            (row_middle - tall / 2.0)
                .round()
                .min(whole.bottom() - of(EDGE) - tall),
            wide,
            tall,
        );
        let buttons = deeds
            .into_iter()
            .enumerate()
            .map(|(place, deed)| {
                let button = Rect::new(
                    rect.x + of(4.0) + of(32.0) * place as f32,
                    rect.y + of(4.0),
                    of(30.0),
                    of(30.0),
                );

                (deed, button)
            })
            .collect();

        Some(Bar { rect, buttons })
    }

    fn preview_beside(
        &self,
        card: Rect,
        row_middle: Option<f32>,
        whole: Rect,
        measure: &Measure,
    ) -> Option<Preview> {
        const TALLEST_BODY: f32 = 248.0;
        const SHORTEST_BODY: f32 = 60.0;
        const COLOUR: f32 = 110.0;

        let of = |length: f32| measure.of(length).round();

        let kept = self.at(self.chosen)?;
        let across = of(PREVIEW_WIDE - 2.0 * PREVIEW_AROUND);
        let lines_tall = |count: usize| count as f32 * PREVIEW_LINE + 2.0 * PREVIEW_AROUND;
        let pictured = |picture: &Picture| {
            let (width, height) = (
                picture.size.width.max(1) as f32,
                picture.size.height.max(1) as f32,
            );

            let scale = (across / width)
                .min(of(TALLEST_BODY - 2.0 * PREVIEW_AROUND) / height)
                .min(measure.scale);

            height * scale / measure.scale + 2.0 * PREVIEW_AROUND
        };
        let larger = self
            .look
            .as_ref()
            .and_then(|look| look.large.as_ref())
            .filter(|(copied, _)| *copied == kept.copied)
            .map(|(_, picture)| picture);

        let (content, wanted) = if self.edit.is_some() {
            (Body::Editor, EDITOR)
        } else if let Some(seen) = kept.what.seen() {
            let picture = larger.unwrap_or(&seen.large);

            (Body::Picture(picture.clone()), pictured(picture))
        } else {
            match &*kept.what {
                What::Text(written) => match written.sort {
                    Sort::Code(_) => {
                        let lines: Vec<String> = written
                            .whole
                            .lines()
                            .take(MOST_LINES)
                            .map(|line| line.chars().take(LONGEST_LINE).collect())
                            .collect();
                        let tall = lines_tall(lines.len());

                        (Body::Code(lines), tall)
                    }

                    Sort::Colour(_) => (Body::Colour, COLOUR),

                    Sort::Short | Sort::Long | Sort::Link => {
                        let lines = wrapped_lines(&written.whole, across, measure);
                        let tall = lines_tall(lines.len());

                        (Body::Words(lines), tall)
                    }
                },

                What::Files { names, .. } => (Body::Names(names.clone()), lines_tall(names.len())),

                What::Picture { .. } | What::Other { .. } => {
                    let lines = vec![kept.what.name()];

                    (Body::Words(lines), lines_tall(1))
                }
            }
        };
        let shown = if self.edit.is_some() {
            EDITOR
        } else {
            wanted.clamp(SHORTEST_BODY, TALLEST_BODY)
        };

        let panel = beside_the_card(
            card,
            row_middle.unwrap_or(card.y + card.height / 2.0),
            preview_tall(shown),
            whole,
            measure,
        );
        let head = Rect::new(panel.x, panel.y, panel.width, of(PREVIEW_HEAD));

        let body = Rect::new(panel.x, head.bottom() + of(1.0), panel.width, of(shown));
        let foot = Rect::new(
            panel.x,
            body.bottom() + of(1.0),
            panel.width,
            of(PREVIEW_FOOT),
        );

        let (first, second) = if self.edit.is_some() {
            (common::save(), Some(common::cancel()))
        } else {
            (
                common::paste(),
                Deed::PastePlain
                    .can_be_done_with(kept)
                    .then_some(words::plain_text()),
            )
        };
        let button = |name: &str, x: f32| {
            let wide = measure.width_as(Size::Plain, true, name).ceil() + of(26.0);

            Rect::new(x, foot.y + of(8.0), wide, of(30.0))
        };

        let paste = button(first, foot.x + of(8.0));
        let plain = second.map(|name| button(name, paste.right() + of(8.0)));
        let close = self.edit.is_none().then(|| {
            let wide = measure.width_in(Size::Small, words::left_closes()).ceil() + of(8.0);

            Rect::new(
                foot.right() - of(4.0) - wide,
                foot.y + of(8.0),
                wide,
                of(30.0),
            )
        });
        let most = if self.edit.is_some() {
            0.0
        } else {
            (wanted - shown).max(0.0)
        };

        Some(Preview {
            card: panel,
            head,
            body,
            foot,
            content,
            scrolled: self
                .look
                .as_ref()
                .map_or(0.0, |look| look.scrolled.clamp(0.0, most)),
            most,
            paste,
            plain,
            close,
        })
    }

    pub fn keep_in_sight(&mut self, whole: Rect, measure: &Measure) {
        let is_pinned = self.chosen >= self.recent.len();
        let first = if is_pinned { self.recent.len() } else { 0 };
        let above: f32 = (first..self.chosen).map(|row| self.row_tall(row)).sum();
        let below = above + self.row_tall(self.chosen);
        let laid = self.laid(whole, measure);

        let (view, scrolled) = if is_pinned {
            (laid.pinned_view, &mut self.pinned_scrolled)
        } else {
            (laid.recent_view, &mut self.scrolled)
        };
        let seen = view.height / measure.scale;

        *scrolled = scrolled.clamp((below - seen).min(above).max(0.0), above);
    }

    pub fn is_cut(&self, row: usize, whole: Rect, measure: &Measure) -> bool {
        const BESIDE_THE_TEXT: f32 = 100.0;

        let Some(kept) = self.at(row) else {
            return false;
        };
        let across = self.laid(whole, measure).recent_view.width - measure.of(BESIDE_THE_TEXT);
        let size = match &*kept.what {
            What::Text(written) if matches!(written.sort, Sort::Code(_)) => Size::Code,
            _ => Size::Plain,
        };

        measure.width_in(size, &kept.what.name()) > across
    }
}

impl Layout {
    pub fn part_at(&self, x: f32, y: f32) -> Part {
        let is_on = |rect: Option<Rect>| rect.is_some_and(|rect| rect.holds(x, y));

        if let Some(preview) = &self.preview {
            let is_edited = matches!(preview.content, Body::Editor);

            if preview.paste.holds(x, y) {
                return if is_edited {
                    Part::Save
                } else {
                    Part::PreviewPaste
                };
            }

            if is_on(preview.plain) {
                return if is_edited {
                    Part::Cancel
                } else {
                    Part::PreviewPlain
                };
            }

            if is_on(preview.close) {
                return Part::PreviewClose;
            }

            if is_edited && preview.body.holds(x, y) {
                return Part::Editor;
            }

            if preview.card.holds(x, y) {
                return Part::Preview;
            }
        }

        if let Some(bar) = &self.bar {
            if let Some(place) = bar.buttons.iter().position(|(_, rect)| rect.holds(x, y)) {
                return Part::Bar(place);
            }

            if bar.rect.holds(x, y) {
                return Part::BesideTheBar;
            }
        }

        if self.undo.is_some_and(|(_, button)| button.holds(x, y)) {
            return Part::Undo;
        }

        if is_on(self.sweep) {
            return Part::Sweep;
        }

        let in_a_view = self.recent_view.holds(x, y) || self.pinned_view.holds(x, y);

        if in_a_view && let Some(row) = self.rows.iter().find(|row| row.rect.holds(x, y)) {
            return Part::Row(row.row);
        }

        if let Some(bar) = &self.bar {
            let (from, to) = if bar.rect.x >= self.card.right() {
                (self.card.right() - 8.0, bar.rect.x)
            } else {
                (bar.rect.right(), self.card.x + 8.0)
            };

            if Rect::new(from, bar.rect.y, to - from, bar.rect.height).holds(x, y) {
                return Part::BesideTheBar;
            }
        }

        if self.card.holds(x, y) {
            return Part::Card;
        }

        if let Some(preview) = &self.preview {
            let (from, to) = if preview.card.x >= self.card.right() {
                (self.card.right(), preview.card.x)
            } else {
                (preview.card.right(), self.card.x)
            };

            if Rect::new(from, preview.card.y, to - from, preview.card.height).holds(x, y) {
                return Part::Preview;
            }
        }

        Part::Outside
    }
}

fn whole_pixels(length: f32, scale: f32) -> f32 {
    (length * scale).floor()
}

fn fitting(tall: f32, whole: Rect, measure: &Measure) -> f32 {
    tall.min(TALLEST)
        .min(whole.height / measure.scale - 2.0 * EDGE)
}

pub fn from_the_start(x: f32, whole: Rect, is_leftward: bool) -> f32 {
    if is_leftward {
        whole.right() - (x - whole.x)
    } else {
        x
    }
}

pub fn hung(
    (x, y): (i32, i32),
    opening: f32,
    (wide, tall): (f32, f32),
    whole: Rect,
    measure: &Measure,
) -> Rect {
    let of = |length: f32| measure.of(length).round();

    let edge = of(EDGE);
    let (right, bottom) = (whole.right() - edge, whole.bottom() - edge);
    let (wide, tall) = (of(wide).min(whole.width - 2.0 * edge), of(tall));
    let x = from_the_start(whole.x + of(x as f32), whole, spoken().is_leftward());
    let y = whole.y + of(y as f32);

    let left = if x + wide <= right { x } else { x - wide };
    let grows_up = y + of(fitting(opening, whole, measure)) > bottom;
    let top = if grows_up { y.min(bottom) - tall } else { y };

    Rect::new(
        left.min(right - wide).max(whole.x + edge),
        top.min(bottom - tall).max(whole.y + edge),
        wide,
        tall,
    )
}

fn preview_tall(body: f32) -> f32 {
    PREVIEW_HEAD + body + PREVIEW_FOOT + 2.0
}

fn beside_the_card(card: Rect, middle: f32, tall: f32, whole: Rect, measure: &Measure) -> Rect {
    let of = |length: f32| measure.of(length).round();

    let edge = of(EDGE_OF_A_PANEL);
    let wide = of(PREVIEW_WIDE).min(whole.width - 2.0 * edge);
    let tall = of(tall);

    let x = if card.right() + of(BETWEEN) + wide <= whole.right() - edge {
        card.right() + of(BETWEEN)
    } else {
        card.x - of(BETWEEN) - wide
    };

    Rect::new(
        x.max(whole.x + edge),
        (middle - tall / 2.0)
            .round()
            .min(whole.bottom() - edge - tall)
            .max(whole.y + edge),
        wide,
        tall,
    )
}

fn wrapped_lines(text: &str, across: f32, measure: &Measure) -> Vec<String> {
    const MOST_LOOKED_AT: usize = 3000;

    let end = text
        .char_indices()
        .nth(MOST_LOOKED_AT)
        .map_or(text.len(), |(end, _)| end);
    let mut lines = Vec::new();

    for line in text[..end].lines() {
        if lines.len() >= MOST_LINES {
            break;
        }

        let left = MOST_LINES - lines.len();
        let wrapped = measure.wrapped(Size::Plain, line, across, left);

        if wrapped.is_empty() {
            lines.push(String::new());
        } else {
            lines.extend(wrapped);
        }
    }

    lines
}
