use std::{ops::Range, sync::Arc};

use vde_core::Rgb;
use vde_document::{Row, Rows, TabStop, advanced};
use vde_syntax::{Kind, Span, is_in_prose, matching_bracket};
use vde_theme::CodeColours;
use vde_widgets::{Lettered, POINTS_OF_A_CELL, Rect, Shape, Word, mixed, named};

use super::{Deed, Pen, RADIUS};
use crate::{
    editor::{Board, Viewport},
    element::Editor,
    heard::Label,
};

#[derive(Default)]
struct Line {
    words: Vec<Word>,
    column: usize,
    stop: TabStop,
}

#[derive(Default)]
struct Coloured {
    first_line: usize,
    spans: Vec<Vec<Span>>,
    colours: Option<CodeColours>,
}

struct Laid<'a> {
    rows: &'a Rows<'a>,
    row: Row,
    shown: Range<usize>,
    at: Rect,
    cell: f32,
}

impl Coloured {
    fn of_the_line(&self, line: usize) -> &[Span] {
        line.checked_sub(self.first_line)
            .and_then(|at| self.spans.get(at))
            .map_or(&[], Vec::as_slice)
    }

    fn colour_of(&self, kind: Kind, plain: Rgb) -> Rgb {
        let Some(colours) = &self.colours else {
            return plain;
        };

        match kind {
            Kind::Comment => colours.comment,
            Kind::String => colours.string,
            Kind::Escape => colours.escape,
            Kind::Number => colours.number,
            Kind::Keyword => colours.keyword,
            Kind::Type => colours.kind,
            Kind::Constant => colours.constant,
            Kind::Function => colours.function,
            Kind::Attribute => colours.attribute,
            Kind::Key => colours.key,
            Kind::Operator => colours.operator,
            Kind::Heading => colours.heading,
            Kind::Emphasis => colours.emphasis,
            Kind::Link => colours.link,
            Kind::Added => colours.added,
            Kind::Removed => colours.removed,
        }
    }
}

impl Line {
    fn write_coloured(
        &mut self,
        text: &str,
        along: usize,
        row: usize,
        mut column: usize,
        (coloured, line, plain): (&Coloured, usize, Rgb),
    ) -> usize {
        let spans = coloured.of_the_line(line);
        let first = spans.partition_point(|span| span.end <= along);
        let end = along + text.len();
        let mut reached = along;

        for span in spans[first..].iter().take_while(|span| span.start < end) {
            let (from, to) = (span.start.max(reached), span.end.min(end));

            column = self.write(&text[reached - along..from - along], row, column, plain);
            column = self.write(
                &text[from - along..to - along],
                row,
                column,
                coloured.colour_of(span.kind, plain),
            );

            if span.kind == Kind::Heading
                && let Some(word) = self.words.last_mut()
            {
                word.is_bold = true;
            }

            reached = to;
        }

        self.write(&text[reached - along..], row, column, plain)
    }

    fn recolour(&mut self, row: usize, columns: &Range<usize>, colour: Rgb) {
        for word in std::mem::take(&mut self.words) {
            if word.row != row {
                self.words.push(word);
                continue;
            }

            let mut column = word.column;
            let first = self.words.len();

            for letter in word.text.chars() {
                let colour = if columns.contains(&column) {
                    colour
                } else {
                    word.colour
                };

                match self.words[first..].last_mut() {
                    Some(last) if last.colour == colour => last.text.push(letter),

                    _ => self.words.push(Word {
                        row,
                        column,
                        text: letter.to_string(),
                        colour,
                        is_bold: word.is_bold,
                    }),
                }

                column = advanced(column, letter, self.stop);
            }
        }
    }

    fn write(&mut self, text: &str, row: usize, mut column: usize, colour: Rgb) -> usize {
        let mut word = String::new();

        self.column = column;

        for letter in text.chars() {
            if letter == '\t' {
                self.end_a_word(&mut word, row, colour);
                column = advanced(column, letter, self.stop);
                self.column = column;
                continue;
            }

            match letter {
                '\r' | '\n' => {}
                letter if letter.is_control() => word.push('·'),
                letter => word.push(letter),
            }

            column = advanced(column, letter, self.stop);
        }

        self.end_a_word(&mut word, row, colour);
        column
    }

    fn end_a_word(&mut self, word: &mut String, row: usize, colour: Rgb) {
        if !word.is_empty() {
            self.words.push(Word {
                row,
                column: self.column,
                text: std::mem::take(word),
                colour,
                is_bold: false,
            });
        }
    }
}

impl<M: Clone> Pen<'_, '_, M> {
    pub(super) fn draw_editor(&mut self, editor: &Editor<M>, rect: Rect) {
        let who = named(("editor", &editor.key));
        let board = Board::laid_out(
            rect,
            self.on.measure,
            editor.share,
            editor.wraps,
            editor.is_numbered,
            editor.shown.text.lines(),
        );
        let view = self
            .look
            .editors
            .get(&editor.key)
            .copied()
            .unwrap_or_default();

        let board = board.pushed_down(view.pushed);

        let is_focused = self.look.focused == Some(who);
        let behind = self.behind;

        if editor.tall.is_some() {
            self.draw_a_box(rect, is_focused);
        }

        let outer = self.on.clip_within(rect);
        let island = self.on.island_within(rect);

        self.draw_the_text(editor, &board, &view, is_focused);
        self.draw_the_bars(&board, &view, editor);
        self.on.island_to(island);
        self.on.clip_to(outer);
        self.behind = behind;

        self.call(who, || {
            let selection = editor.shown.selection;

            Label::default().written_in(&editor.shown.text, selection.anchor, selection.head)
        });
        self.target(
            who,
            rect,
            Deed::Edit {
                key: editor.key.clone(),
                board,
            },
            editor.menu.clone(),
        );
    }

    fn draw_a_box(&mut self, rect: Rect, is_focused: bool) {
        let wear = *self.on.wear;
        let radius = self.on.of(RADIUS);

        self.on.fill(rect, wear.raised, radius);

        if is_focused {
            let thin = self.on.thin();

            self.on.border(rect, wear.accent_ink, radius, thin);
        }

        self.behind = wear.raised;
    }

    fn draw_the_text(
        &mut self,
        editor: &Editor<M>,
        board: &Board,
        view: &Viewport,
        is_focused: bool,
    ) {
        let wear = *self.on.wear;
        let snapshot = &editor.shown;
        let text = &snapshot.text;
        let rows = board.rows(text);
        let selection = snapshot.selection;
        let chosen = selection.range();

        let is_found = editor
            .marked
            .as_ref()
            .is_some_and(|needle| needle.is_at(text, chosen.clone()));
        let head_line = text.line_of(selection.head);
        let head_row = rows.of(selection.head);
        let composing = if is_focused { self.on.composing } else { "" };

        let (top, shown) = board.rows_shown(view, text);
        let top = top.round();
        let across = view.across.round();
        let first_column = (across / board.cell) as usize;

        let origin = board.text.x - across + first_column as f32 * board.cell;
        let stop = text.tab_stop();
        let coloured = self.coloured(editor, &shown);
        let (mut written, mut numbers) = (
            Line {
                stop,
                ..Line::default()
            },
            Line::default(),
        );
        let mut fills = Vec::new();
        let mut lit_words = Vec::new();
        let mut caret = None;
        let mut underline = None;

        for (place, row) in shown.iter().copied().enumerate() {
            let y = top + place as f32 * board.row;
            let is_of_the_head = row.line == head_line;

            if is_of_the_head && editor.tall.is_none() {
                let lit = mixed(self.behind, wear.raised, 0.55);

                self.on.fill(
                    Rect::new(board.area.x, y, board.area.width, board.row),
                    lit,
                    0.0,
                );
            }

            if editor.is_numbered && rows.is_the_first_of_its_line(row) {
                let number = (row.line + 1).to_string();
                let ink = if is_of_the_head { wear.text } else { wear.off };

                numbers.write(
                    &number,
                    place,
                    board.digits.saturating_sub(number.len()) + 2,
                    ink,
                );
            }

            let shown = board.shown_of(view, &rows, row);
            let laid = Laid {
                rows: &rows,
                row,
                shown: shown.clone(),
                at: Rect::new(board.text.x - across, y, 0.0, board.row),
                cell: board.cell,
            };

            self.lie_below(editor, &laid, &mut fills);

            let lit = chosen.start.max(shown.start)..chosen.end.min(shown.end);

            if is_found && !lit.is_empty() {
                let column_of = |at| rows.column_of(row, at).saturating_sub(first_column);

                lit_words.push((place, column_of(lit.start)..column_of(lit.end)));
            }

            let base = rows.column_of(row, shown.start);
            let has_the_caret = row.start == head_row.start && row.line == head_row.line;
            let cut = if has_the_caret {
                selection.head.clamp(shown.start, shown.end)
            } else {
                shown.end
            };
            let column_on_screen = |column: usize| column.saturating_sub(first_column);
            let before = text.slice(shown.start..cut);
            let after = text.slice(cut..shown.end);
            let line_start = text.line_start(row.line);
            let inks = (&coloured, row.line, wear.text);
            let reached = |column, held: &str| {
                held.chars()
                    .fold(column, |column, letter| advanced(column, letter, stop))
            };

            written.write_coloured(
                &before,
                shown.start - line_start,
                place,
                column_on_screen(base),
                inks,
            );

            let caret_column = reached(base, &before);
            let mut next = caret_column;

            if has_the_caret {
                let x = board.text.x + caret_column as f32 * board.cell - across;

                if !composing.is_empty() {
                    next = reached(next, composing);
                    underline = Some(Rect::new(
                        x,
                        y + board.row - self.on.thin() - 1.0,
                        (next - caret_column) as f32 * board.cell,
                        self.on.thin(),
                    ));
                    written.write(composing, place, column_on_screen(caret_column), wear.text);
                }

                if is_focused {
                    let wide = self.on.of(2.0).max(1.0);
                    let end = board.text.x + next as f32 * board.cell - across;

                    caret = Some((
                        Rect::new(end.round(), y + 1.0, wide, board.row - 2.0),
                        Rect::new(x.round(), y + 1.0, wide, board.row - 2.0),
                    ));
                }
            }

            written.write_coloured(
                &after,
                cut - line_start,
                place,
                column_on_screen(next),
                inks,
            );
        }

        for (place, columns) in lit_words {
            written.recolour(place, &columns, wear.on_accent);
        }

        let text_area = Rect::new(
            board.area.x + board.gutter,
            board.area.y,
            board.area.width - board.gutter,
            board.area.height,
        );
        let outer = self.on.clip_within(text_area);

        for (rect, colour) in fills {
            self.on.fill(rect, colour, 0.0);
        }

        if is_focused && chosen.is_empty() {
            self.mark_the_brackets(editor, (board, view, &coloured), (top, &shown));
        }

        self.write_in_cells(written.words, board, editor.share, (origin, top));

        if let Some(underline) = underline {
            self.on.fill(underline, wear.accent_ink, 0.0);
        }

        if let Some((caret, typed_at)) = caret {
            self.on.typed_at = Some(typed_at);
            self.on.fill(caret, wear.accent_ink, 0.0);
        }

        if let Some(at) = view.landing.and_then(|at| board.caret_of(view, text, at)) {
            let wide = self.on.of(2.0).max(1.0);

            self.on.fill(
                Rect::new(at.x.round(), at.y.round() + 1.0, wide, board.row - 2.0),
                wear.text,
                0.0,
            );
        }

        self.on.clip_to(outer);

        if editor.is_numbered {
            self.write_in_cells(numbers.words, board, editor.share, (board.area.x, top));
        }
    }

    fn coloured(&self, editor: &Editor<M>, shown: &[Row]) -> Coloured {
        let (Some(colouring), Some(first), Some(last)) =
            (&editor.colouring, shown.first(), shown.last())
        else {
            return Coloured::default();
        };

        Coloured {
            first_line: first.line,
            spans: colouring.lines(&editor.shown.text, first.line..last.line + 1),
            colours: Some(CodeColours::of(self.on.wear)),
        }
    }

    fn mark_the_brackets(
        &mut self,
        editor: &Editor<M>,
        (board, view, coloured): (&Board, &Viewport, &Coloured),
        (top, shown): (f32, &[Row]),
    ) {
        const LOOKED_BESIDE: usize = 4096;

        let text = &editor.shown.text;
        let rows = board.rows(text);

        let looked_at: Vec<Range<usize>> = shown
            .iter()
            .map(|row| {
                if board.columns.is_some() {
                    return row.start..row.end;
                }

                let seen = board.shown_of(view, &rows, *row);
                let start = seen.start.saturating_sub(LOOKED_BESIDE).max(row.start);
                let end = (seen.end + LOOKED_BESIDE).min(row.end);

                text.floor_to_a_letter(start)..text.floor_to_a_letter(end)
            })
            .collect();
        let found = matching_bracket(text, editor.shown.selection.head, &looked_at, |at| {
            let line = text.line_of(at);

            is_in_prose(coloured.of_the_line(line), at - text.line_start(line))
        });
        let Some((one, other)) = found else {
            return;
        };
        let wear = *self.on.wear;
        let (thin, radius) = (self.on.thin(), self.on.of(3.0));
        let lit = mixed(self.behind, wear.accent, 0.2);

        for at in [one, other] {
            let Some(place) = shown
                .iter()
                .position(|row| (row.start..row.end).contains(&at))
            else {
                continue;
            };
            let column = rows.column_of(shown[place], at);

            let rect = Rect::new(
                (board.text.x + column as f32 * board.cell - view.across.round()).round(),
                top + place as f32 * board.row,
                board.cell.round(),
                board.row,
            );

            self.on.fill(rect, lit, radius);
            self.on.border(rect, wear.accent_ink, radius, thin);
        }
    }

    fn lie_below(&self, editor: &Editor<M>, laid: &Laid<'_>, fills: &mut Vec<(Rect, Rgb)>) {
        let Laid {
            rows,
            row,
            ref shown,
            at,
            cell,
        } = *laid;
        let wear = self.on.wear;
        let text = rows.text;
        let chosen = editor.shown.selection.range();

        let base = rows.column_of(row, shown.start);
        let held = text.slice(shown.clone());
        let stop = text.tab_stop();

        let column_of = |place: usize| {
            held[..place - shown.start]
                .chars()
                .fold(base, |column, letter| advanced(column, letter, stop))
        };
        let mut lay = |from: usize, to: usize, colour: Rgb| {
            if to > from {
                let fill = Rect {
                    x: at.x + from as f32 * cell,
                    width: (to - from) as f32 * cell,
                    ..at
                };

                fills.push((fill, colour));
            }
        };

        if let Some(needle) = &editor.marked {
            const BYTES_OF_A_LETTER: usize = 4;

            let reach = needle.sought().len() * BYTES_OF_A_LETTER;
            let line = text.line_start(row.line)..text.line_end(row.line);

            let start = text.floor_to_a_letter(shown.start.saturating_sub(reach).max(line.start));
            let end = text.floor_to_a_letter((shown.end + reach).min(line.end));

            let around = text.slice(start..end);
            let marked = mixed(self.behind, wear.accent, 0.24);

            for found in needle.matches_in(&around) {
                let is_chosen =
                    start + found.start == chosen.start && start + found.end == chosen.end;
                let from = (start + found.start).max(shown.start);
                let to = (start + found.end).min(shown.end);

                if from < to && !is_chosen {
                    lay(column_of(from), column_of(to), marked);
                }
            }
        }

        if chosen.is_empty() {
            return;
        }

        let is_found = editor
            .marked
            .as_ref()
            .is_some_and(|needle| needle.is_at(text, chosen.clone()));
        let selected = if is_found {
            wear.accent
        } else {
            mixed(self.behind, wear.accent, 0.35)
        };
        let from = chosen.start.clamp(shown.start, shown.end);
        let to = chosen.end.clamp(shown.start, shown.end);

        if from < to {
            lay(column_of(from), column_of(to), selected);
        }

        let breaks_after = row.end == text.line_end(row.line) && shown.end == row.end;

        if breaks_after && chosen.start <= row.end && chosen.end > row.end {
            let end = column_of(row.end);

            lay(end, end + 1, selected);
        }
    }

    fn write_in_cells(&mut self, words: Vec<Word>, board: &Board, share: f32, (x, y): (f32, f32)) {
        const PLAIN: u16 = 400;
        const BOLD: u16 = 700;

        if words.is_empty() {
            return;
        }

        self.on.shapes.push(Shape::Specimen {
            rect: Rect::new(x, y + (board.spacing / 2.0).floor(), board.area.width, 0.0),
            words,
            lettered: Lettered {
                family: Arc::from(""),
                points: POINTS_OF_A_CELL * share,
                weight: PLAIN,
                bold_weight: BOLD,
                bold: None,
                features: Arc::default(),
                letter_spacing: 0.0,
                line_spacing: board.spacing,
                joins: false,
            },
            behind: self.behind,
            opacity: 1.0,
        });
    }

    fn draw_the_bars(&mut self, board: &Board, view: &Viewport, editor: &Editor<M>) {
        let wear = *self.on.wear;
        let measure = self.on.measure;
        let text = &editor.shown.text;

        let bars = [
            board.bar_down(view, text, measure),
            board.bar_across(view, text, measure),
        ];
        let colour = mixed(wear.ground, wear.text, 0.3);

        for bar in bars.into_iter().flatten() {
            let radius = bar.thumb.width.min(bar.thumb.height) / 2.0;

            self.on.fill(bar.thumb, colour, radius);
        }
    }
}
