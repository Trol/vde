use std::cell::RefCell;

use unicode_segmentation::UnicodeSegmentation;

use crate::{
    rope::Rope,
    span::{TabStop, advanced},
};

const PIECE: usize = 4096;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub start: usize,
    pub end: usize,
    pub line: usize,
}

#[derive(Debug, Default)]
struct Cut {
    start: usize,
    end: usize,
    rows: Vec<usize>,
}

#[derive(Debug)]
pub struct Rows<'a> {
    pub text: &'a Rope,
    wraps_at: Option<usize>,
    last: RefCell<Cut>,
}

impl<'a> Rows<'a> {
    pub fn new(text: &'a Rope, wraps_at: Option<usize>) -> Self {
        Self {
            text,
            wraps_at,
            last: RefCell::default(),
        }
    }

    pub fn of(&self, at: usize) -> Row {
        let line = self.text.line_of(at);
        let (from, to) = (self.text.line_start(line), self.text.line_end(line));

        let at = at.clamp(from, to);

        let Some(columns) = self.wraps_at else {
            return Row {
                start: from,
                end: to,
                line,
            };
        };
        let cut = |piece: usize| {
            if piece * PIECE >= to - from {
                to
            } else {
                self.text.floor_to_a_shown_letter(from + piece * PIECE)
            }
        };
        let mut piece = (at - from).min((to - from).saturating_sub(1)) / PIECE;

        if at < to && cut(piece + 1) <= at {
            piece += 1;
        }

        let (start, end) = (cut(piece), cut(piece + 1));
        let mut last = self.last.borrow_mut();

        if last.rows.is_empty() || (last.start, last.end) != (start, end) {
            *last = Cut {
                start,
                end,
                rows: wrapped(&self.text.slice(start..end), columns, self.text.tab_stop()),
            };
        }

        let place = last.rows.partition_point(|begins| start + begins <= at) - 1;

        Row {
            start: start + last.rows[place],
            end: last.rows.get(place + 1).map_or(end, |next| start + next),
            line,
        }
    }

    pub fn after(&self, row: Row) -> Option<Row> {
        if row.end < self.text.line_end(row.line) {
            return Some(self.of(row.end));
        }

        (row.line + 1 < self.text.lines()).then(|| self.of(self.text.line_start(row.line + 1)))
    }

    pub fn before(&self, row: Row) -> Option<Row> {
        if row.start > self.text.line_start(row.line) {
            return Some(self.of(self.text.previous_letter(row.start)));
        }

        (row.line > 0).then(|| self.of(self.text.line_end(row.line - 1)))
    }

    pub fn is_the_first_of_its_line(&self, row: Row) -> bool {
        row.start == self.text.line_start(row.line)
    }

    pub fn end_of(&self, row: Row) -> usize {
        if row.end < self.text.line_end(row.line) {
            self.text.previous_letter(row.end).max(row.start)
        } else {
            row.end
        }
    }

    pub fn column_of(&self, row: Row, at: usize) -> usize {
        let at = at.clamp(row.start, row.end);

        if self.wraps_at.is_none() {
            return self.text.column_of(at);
        }

        let stop = self.text.tab_stop();

        self.text
            .chunks(row.start..at)
            .flat_map(str::chars)
            .fold(0, |column, letter| advanced(column, letter, stop))
    }

    pub fn at_column(&self, row: Row, column: usize) -> usize {
        if self.wraps_at.is_none() {
            let at = self.text.byte_at_column(row.line, column);

            return self.text.floor_to_a_shown_letter(at);
        }

        let held = self.text.slice(row.start..row.end);
        let mut reached = 0;

        for (at, letter) in held.grapheme_indices(true) {
            reached = advanced_over(reached, letter, self.text.tab_stop());

            if reached > column {
                return row.start + at;
            }
        }

        self.end_of(row)
    }
}

fn advanced_over(column: usize, text: &str, stop: TabStop) -> usize {
    text.chars()
        .fold(column, |column, letter| advanced(column, letter, stop))
}

fn wrapped(text: &str, columns: usize, stop: TabStop) -> Vec<usize> {
    let columns = columns.max(1);
    let mut starts = vec![0];
    let mut row = 0;
    let mut after_a_space = 0;
    let mut reached = 0;

    for (at, letter) in text.grapheme_indices(true) {
        let is_blank = letter.chars().all(char::is_whitespace);
        let mut next = advanced_over(reached, letter, stop);

        if next > columns && at > row && !is_blank {
            row = if after_a_space > row {
                after_a_space
            } else {
                at
            };
            reached = advanced_over(0, &text[row..at], stop);
            next = advanced_over(reached, letter, stop);

            if next > columns && at > row {
                starts.push(row);
                row = at;
                next = advanced_over(0, letter, stop);
            }

            starts.push(row);
        }

        reached = next;

        if is_blank {
            after_a_space = at + letter.len();
        }
    }

    starts
}

#[cfg(test)]
mod tests {
    use super::{PIECE, Row, Rows, wrapped};
    use crate::{rope::Rope, span::TabStop};

    fn all(rows: &Rows<'_>) -> Vec<Row> {
        std::iter::successors(Some(rows.of(0)), |row| rows.after(*row)).collect()
    }

    fn shown(rows: &Rows<'_>) -> Vec<String> {
        all(rows)
            .iter()
            .map(|row| rows.text.slice(row.start..row.end))
            .collect()
    }

    #[test]
    fn a_line_is_broken_after_a_space_and_a_word_too_long_where_it_must_be() {
        let text = Rope::from("the quick brown fox\n\nextraordinarily\n漢字漢字x");
        let rows = Rows::new(&text, Some(7));

        assert_eq!(
            shown(&rows),
            [
                "the ",
                "quick ",
                "brown ",
                "fox",
                "",
                "extraor",
                "dinaril",
                "y",
                "漢字漢",
                "字x"
            ]
        );

        let eight = |text, columns| wrapped(text, columns, TabStop::Eight);

        assert_eq!(eight("ab cdefghij", 7), [0, 3, 10]);
        assert_eq!(eight("a       b", 4), [0, 8]);
        assert_eq!(eight("\t\tx", 4), [0, 2]);
    }

    #[test]
    fn a_row_is_found_again_from_any_of_its_places_and_both_ways() {
        let text = Rope::from("one two three four\r\nfive\n");

        for wraps_at in [None, Some(1), Some(6), Some(80)] {
            let rows = Rows::new(&text, wraps_at);
            let forward = all(&rows);

            let mut back: Vec<Row> =
                std::iter::successors(forward.last().copied(), |row| rows.before(*row)).collect();

            back.reverse();

            assert_eq!(back, forward, "{wraps_at:?}");

            for row in forward {
                for at in row.start..row.end.max(row.start + 1) {
                    assert_eq!(rows.of(at), row, "{wraps_at:?} {at}");
                }
            }
        }
    }

    #[test]
    fn a_column_of_a_row_is_a_place_and_back() {
        let text = Rope::from("\tab漢 cd ef").with_tab_stop(TabStop::Eight);
        let rows = Rows::new(&text, Some(12));
        let first = rows.of(0);

        assert_eq!(rows.at_column(first, 0), 0);
        assert_eq!(rows.at_column(first, 7), 0);
        assert_eq!(rows.at_column(first, 8), 1);
        assert_eq!(rows.at_column(first, 11), 3);
        assert_eq!(rows.column_of(first, 6), 12);
        assert_eq!(rows.at_column(first, 100), rows.end_of(first));
        assert!(rows.end_of(first) < first.end);
    }

    #[test]
    fn a_line_of_a_million_letters_is_wrapped_only_where_it_is_looked_at() {
        let text = Rope::from(&*"word ".repeat(200_000));
        let rows = Rows::new(&text, Some(80));
        let middle = rows.of(500_000);

        let next = rows.after(middle).unwrap();
        let last = rows.of(text.len());

        assert!(middle.start <= 500_000 && 500_000 < middle.end);
        assert!(middle.end - middle.start <= 80);
        assert_eq!(next.start, middle.end);
        assert_eq!(rows.before(next), Some(middle));
        assert_eq!(last.end, text.len());
        assert_eq!(rows.after(last), None);

        let around_a_cut = rows.of(PIECE - 1);

        assert_eq!(rows.after(around_a_cut).unwrap().start, around_a_cut.end);
    }
}
