use std::{ops::Range, sync::Arc};

use vde_core::Rgb;
use vde_document::{Row, Rows, advanced};
use vde_widgets::{Lettered, POINTS_OF_A_CELL, Rect, Shape, Word, mixed, named};

use super::{Deed, Pen, RADIUS};
use crate::{
    editor::{Board, Viewport},
    element::Editor,
};

#[derive(Default)]
struct Line {
    words: Vec<Word>,
    column: usize,
}

struct Laid<'a> {
    rows: &'a Rows<'a>,
    row: Row,
    shown: Range<usize>,
    at: Rect,
    cell: f32,
}

impl Line {
    fn write(&mut self, text: &str, row: usize, mut column: usize, colour: Rgb) -> usize {
        let mut word = String::new();

        self.column = column;

        for letter in text.chars() {
            if letter == '\t' {
                self.end_a_word(&mut word, row, colour);
                column = advanced(column, letter);
                self.column = column;
                continue;
            }

            match letter {
                '\r' | '\n' => {}
                letter if letter.is_control() => word.push('·'),
                letter => word.push(letter),
            }

            column = advanced(column, letter);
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

        let is_focused = self.look.focused == Some(who);
        let behind = self.behind;

        if editor.tall.is_some() {
            self.draw_a_box(rect, is_focused);
        }

        let outer = self.on.clip_within(rect);

        self.draw_the_text(editor, &board, &view, is_focused);
        self.draw_the_bars(&board, &view, editor);
        self.on.clip_to(outer);
        self.behind = behind;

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
        let head_line = text.line_of(selection.head);
        let head_row = rows.of(selection.head);
        let composing = if is_focused { self.on.composing } else { "" };

        let (top, shown) = board.rows_shown(view, text);
        let top = top.round();
        let across = view.across.round();
        let first_column = (across / board.cell) as usize;
        let origin = board.text.x - across + first_column as f32 * board.cell;
        let (mut written, mut numbers) = (Line::default(), Line::default());
        let mut fills = Vec::new();
        let mut caret = None;
        let mut underline = None;

        for (place, row) in shown.iter().copied().enumerate() {
            let y = top + place as f32 * board.row;
            let is_of_the_head = row.line == head_line;

            if is_of_the_head && is_focused && chosen.is_empty() {
                let lit = mixed(self.behind, wear.raised, 0.55);

                self.on.fill(
                    Rect::new(
                        board.area.x + board.gutter,
                        y,
                        board.area.width - board.gutter,
                        board.row,
                    ),
                    lit,
                    0.0,
                );
            }

            if editor.is_numbered && rows.is_the_first_of_its_line(row) {
                let number = (row.line + 1).to_string();
                let ink = if is_of_the_head { wear.text } else { wear.dim };

                numbers.write(
                    &number,
                    place,
                    board.digits.saturating_sub(number.len()) + 1,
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

            written.write(&before, place, column_on_screen(base), wear.text);

            let caret_column = before.chars().fold(base, advanced);
            let mut next = caret_column;

            if has_the_caret {
                let x = board.text.x + caret_column as f32 * board.cell - across;

                if !composing.is_empty() {
                    next = composing.chars().fold(next, advanced);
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

            written.write(&after, place, column_on_screen(next), wear.text);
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

        self.write_in_cells(written.words, board, editor.share, (origin, top));

        if let Some(underline) = underline {
            self.on.fill(underline, wear.accent_ink, 0.0);
        }

        if let Some((caret, typed_at)) = caret {
            self.on.typed_at = Some(typed_at);
            self.on.fill(caret, wear.accent_ink, 0.0);
        }

        self.on.clip_to(outer);

        if editor.is_numbered {
            let thin = self.on.thin();
            let line = wear.line;

            self.write_in_cells(numbers.words, board, editor.share, (board.area.x, top));
            self.on.fill(
                Rect::new(
                    board.area.x + board.gutter - thin,
                    board.area.y,
                    thin,
                    board.area.height,
                ),
                line,
                0.0,
            );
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
        let column_of = |place: usize| held[..place - shown.start].chars().fold(base, advanced);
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
            let marked = mixed(self.behind, wear.warning, 0.3);

            for found in needle.matches_in(&around) {
                let from = (start + found.start).max(shown.start);
                let to = (start + found.end).min(shown.end);

                if from < to {
                    lay(column_of(from), column_of(to), marked);
                }
            }
        }

        if chosen.is_empty() {
            return;
        }

        let selected = mixed(self.behind, wear.accent, 0.35);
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
