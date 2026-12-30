use unicode_width::UnicodeWidthChar;

pub const TAB: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stretch {
    before: usize,
    after: Option<usize>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Span {
    first: Stretch,
    inner: usize,
    last: Option<Stretch>,
}

impl Stretch {
    pub fn applied_to(self, column: usize) -> usize {
        match self.after {
            None => column + self.before,
            Some(after) => next_stop(column + self.before) + after,
        }
    }

    fn take(&mut self, letter: char) {
        match &mut self.after {
            Some(after) => *after = advanced(*after, letter),
            None if letter == '\t' => self.after = Some(0),
            None => self.before = advanced(self.before, letter),
        }
    }

    fn then(self, next: Self) -> Self {
        match self.after {
            Some(after) => Self {
                before: self.before,
                after: Some(next.applied_to(after)),
            },
            None => Self {
                before: self.before + next.before,
                after: next.after,
            },
        }
    }
}

impl Span {
    pub fn of(text: &str) -> Self {
        let mut span = Self::default();
        let mut line = Stretch::default();
        let mut is_first = true;

        for letter in text.chars() {
            if letter == '\n' {
                if is_first {
                    span.first = line;
                    is_first = false;
                } else {
                    span.inner = span.inner.max(line.applied_to(0));
                }

                line = Stretch::default();
            } else {
                line.take(letter);
            }
        }

        if is_first {
            span.first = line;
        } else {
            span.last = Some(line);
        }

        span
    }

    pub fn then(self, next: Self) -> Self {
        let Some(open) = self.last else {
            return Self {
                first: self.first.then(next.first),
                inner: next.inner,
                last: next.last,
            };
        };
        let joined = open.then(next.first);

        match next.last {
            None => Self {
                last: Some(joined),
                ..self
            },
            Some(_) => Self {
                first: self.first,
                inner: self.inner.max(joined.applied_to(0)).max(next.inner),
                last: next.last,
            },
        }
    }

    pub fn column_after(self, column: usize) -> usize {
        self.last.unwrap_or(self.first).applied_to(column)
    }

    pub fn widest(self) -> usize {
        self.first
            .applied_to(0)
            .max(self.inner)
            .max(self.last.map_or(0, |last| last.applied_to(0)))
    }
}

pub fn advanced(column: usize, letter: char) -> usize {
    match letter {
        '\t' => next_stop(column),
        '\r' | '\n' => column,
        ' '..='~' => column + 1,
        letter if letter.is_control() => column + 1,
        letter => column + letter.width().unwrap_or(0),
    }
}

const fn next_stop(column: usize) -> usize {
    (column / TAB + 1) * TAB
}

#[cfg(test)]
mod tests {
    use super::{Span, TAB, advanced};

    fn walked(text: &str) -> usize {
        text.split('\n')
            .map(|line| line.chars().fold(0, advanced))
            .max()
            .unwrap_or(0)
    }

    #[test]
    fn a_text_is_as_wide_however_it_was_cut_in_two() {
        let text = "a\tbc\n\t\t漢字\r\nlong line without a tab\nx\u{301}\ty\tz\n\t";

        for cut in (0..=text.len()).filter(|at| text.is_char_boundary(*at)) {
            let (start, end) = text.split_at(cut);
            let joined = Span::of(start).then(Span::of(end));

            assert_eq!(joined, Span::of(text), "{cut}");
            assert_eq!(joined.widest(), walked(text), "{cut}");
        }
    }

    #[test]
    fn a_tab_goes_to_the_next_stop_and_a_break_takes_no_room() {
        assert_eq!(advanced(0, '\t'), TAB);
        assert_eq!(advanced(TAB - 1, '\t'), TAB);
        assert_eq!(advanced(TAB, '\t'), 2 * TAB);
        assert_eq!(advanced(3, '\r'), 3);
        assert_eq!(advanced(3, '\u{1}'), 4);
        assert_eq!(advanced(3, '漢'), 5);
        assert_eq!(advanced(3, '\u{301}'), 3);
    }
}
