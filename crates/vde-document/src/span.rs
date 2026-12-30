use unicode_width::UnicodeWidthChar;

const STOPS: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabStop {
    Two,
    #[default]
    Four,
    Eight,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stretch {
    before: usize,
    after: Option<[usize; STOPS]>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Span {
    first: Stretch,
    inner: [usize; STOPS],
    last: Option<Stretch>,
}

impl TabStop {
    pub const ALL: [Self; STOPS] = [Self::Two, Self::Four, Self::Eight];

    pub const fn columns(self) -> usize {
        match self {
            Self::Two => 2,
            Self::Four => 4,
            Self::Eight => 8,
        }
    }

    pub const fn of(columns: u32) -> Self {
        match columns {
            0..=2 => Self::Two,
            3..=5 => Self::Four,
            _ => Self::Eight,
        }
    }

    pub const fn next_after(self, column: usize) -> usize {
        (column / self.columns() + 1) * self.columns()
    }
}

impl Stretch {
    pub fn applied_to(self, column: usize, stop: TabStop) -> usize {
        match self.after {
            None => column + self.before,
            Some(after) => stop.next_after(column + self.before) + after[stop as usize],
        }
    }

    fn take(&mut self, letter: char) {
        match &mut self.after {
            Some(after) if letter == '\t' => {
                for stop in TabStop::ALL {
                    after[stop as usize] = stop.next_after(after[stop as usize]);
                }
            }

            Some(after) => {
                let wide = advanced(0, letter, TabStop::default());

                for column in after {
                    *column += wide;
                }
            }

            None if letter == '\t' => self.after = Some([0; STOPS]),
            None => self.before = advanced(self.before, letter, TabStop::default()),
        }
    }

    fn then(self, next: Self) -> Self {
        match self.after {
            Some(after) => Self {
                before: self.before,
                after: Some(TabStop::ALL.map(|stop| next.applied_to(after[stop as usize], stop))),
            },
            None => Self {
                before: self.before + next.before,
                after: next.after,
            },
        }
    }

    fn widths(self) -> [usize; STOPS] {
        TabStop::ALL.map(|stop| self.applied_to(0, stop))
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
                    span.inner = wider(span.inner, line.widths());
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
                inner: wider(wider(self.inner, joined.widths()), next.inner),
                last: next.last,
            },
        }
    }

    pub fn column_after(self, column: usize, stop: TabStop) -> usize {
        self.last.unwrap_or(self.first).applied_to(column, stop)
    }

    pub fn widest(self, stop: TabStop) -> usize {
        self.first
            .applied_to(0, stop)
            .max(self.inner[stop as usize])
            .max(self.last.map_or(0, |last| last.applied_to(0, stop)))
    }
}

pub fn advanced(column: usize, letter: char, stop: TabStop) -> usize {
    match letter {
        '\t' => stop.next_after(column),
        '\r' | '\n' => column,
        ' '..='~' => column + 1,
        letter if letter.is_control() => column + 1,
        letter => column + letter.width().unwrap_or(0),
    }
}

fn wider(one: [usize; STOPS], other: [usize; STOPS]) -> [usize; STOPS] {
    TabStop::ALL.map(|stop| one[stop as usize].max(other[stop as usize]))
}

#[cfg(test)]
mod tests {
    use super::{Span, TabStop, advanced};

    fn walked(text: &str, stop: TabStop) -> usize {
        text.split('\n')
            .map(|line| {
                line.chars()
                    .fold(0, |column, letter| advanced(column, letter, stop))
            })
            .max()
            .unwrap_or(0)
    }

    #[test]
    fn a_text_is_as_wide_however_it_was_cut_in_two_and_however_far_tabs_go() {
        let text = "a\tbc\n\t\t漢字\r\nlong line without a tab\nx\u{301}\ty\tz\n\t";

        for cut in (0..=text.len()).filter(|at| text.is_char_boundary(*at)) {
            let (start, end) = text.split_at(cut);

            let joined = Span::of(start).then(Span::of(end));

            assert_eq!(joined, Span::of(text), "{cut}");

            for stop in TabStop::ALL {
                assert_eq!(joined.widest(stop), walked(text, stop), "{cut} {stop:?}");
            }
        }
    }

    #[test]
    fn a_tab_goes_to_the_next_stop_and_a_break_takes_no_room() {
        for stop in TabStop::ALL {
            let wide = stop.columns();

            assert_eq!(advanced(0, '\t', stop), wide);
            assert_eq!(advanced(wide - 1, '\t', stop), wide);
            assert_eq!(advanced(wide, '\t', stop), 2 * wide);
            assert_eq!(TabStop::of(wide as u32), stop);
        }

        assert_eq!(advanced(3, '\r', TabStop::Four), 3);
        assert_eq!(advanced(3, '\u{1}', TabStop::Four), 4);
        assert_eq!(advanced(3, '漢', TabStop::Four), 5);
        assert_eq!(advanced(3, '\u{301}', TabStop::Four), 3);
    }
}
