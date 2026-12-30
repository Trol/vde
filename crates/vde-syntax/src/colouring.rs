use std::{fmt, ops::Range, sync::Arc};

use parking_lot::Mutex;
use vde_document::Rope;

use crate::{
    language::Language,
    scan::{Span, State, scan},
};

const LINES_BETWEEN_MARKS: usize = 256;
const LONGEST_LINE: usize = 16 * 1024;
const SCANNED_WHILE_DRAWING: usize = 256 * 1024;

type Asks = dyn Fn(Colouring) + Send + Sync;

#[derive(Clone)]
pub struct Colouring(Arc<Shared>);

struct Shared {
    language: Language,
    asks: Box<Asks>,
    known: Mutex<Known>,
}

struct Known {
    text: Rope,
    marks: Vec<State>,
    last_seen: Option<(usize, State)>,
    wanted: usize,
    is_asked: bool,
}

impl Known {
    fn keeps_up_with(&mut self, text: &Rope) {
        if self.text.is_the_same_as(text) {
            return;
        }

        let line = text.line_of(self.text.alike_from_the_start(text));

        self.marks.truncate(line / LINES_BETWEEN_MARKS + 1);
        self.last_seen.take_if(|(seen, _)| *seen > line);
        self.text = text.clone();
    }

    fn nearest_before(&self, line: usize) -> (usize, State) {
        let mark = (line / LINES_BETWEEN_MARKS).min(self.marks.len() - 1);
        let marked = mark * LINES_BETWEEN_MARKS;

        match &self.last_seen {
            Some((seen, state)) if (marked..=line).contains(seen) => (*seen, state.clone()),
            _ => (marked, self.marks[mark].clone()),
        }
    }

    fn mark(&mut self, line: usize, state: &State) {
        if line.is_multiple_of(LINES_BETWEEN_MARKS)
            && line / LINES_BETWEEN_MARKS == self.marks.len()
        {
            self.marks.push(state.clone());
        }
    }
}

impl Colouring {
    pub fn new(language: Language, asks: impl Fn(Self) + Send + Sync + 'static) -> Self {
        Self(Arc::new(Shared {
            language,
            asks: Box::new(asks),
            known: Mutex::new(Known {
                text: Rope::default(),
                marks: vec![State::default()],
                last_seen: None,
                wanted: 0,
                is_asked: false,
            }),
        }))
    }

    pub fn language(&self) -> Language {
        self.0.language
    }

    pub fn lines(&self, text: &Rope, lines: Range<usize>) -> Vec<Vec<Span>> {
        let language = self.language();
        let last = lines.end.min(text.lines());
        let first = lines.start.min(last);

        let mut found = Vec::with_capacity(last - first);
        let mut asks = false;

        {
            let mut known = self.0.known.lock();

            known.keeps_up_with(text);

            let (mut from, mut state) = known.nearest_before(first);
            let is_near = first / LINES_BETWEEN_MARKS < known.marks.len()
                || text.line_start(first) - text.line_start(from) <= SCANNED_WHILE_DRAWING;

            if !is_near {
                known.wanted = first;
                asks = !std::mem::replace(&mut known.is_asked, true);
                (from, state) = (first, State::default());
            }

            each_line(text, from..last, |line, written, is_whole| {
                if is_near {
                    known.mark(line, &state);

                    if line == first {
                        known.last_seen = Some((line, state.clone()));
                    }
                }

                let mut spans = Vec::new();

                let wanted = (line >= first).then_some(&mut spans);

                scan_a_line(language, &mut state, (written, is_whole), wanted);

                if line >= first {
                    found.push(spans);
                }
            });
        }

        if asks {
            (self.0.asks)(self.clone());
        }

        found
    }

    pub fn catch_up(self) {
        let language = self.language();

        loop {
            let (text, at, mut state) = {
                let mut known = self.0.known.lock();

                let at = known.marks.len() - 1;
                let next = (at + 1) * LINES_BETWEEN_MARKS;

                if next > known.wanted || next >= known.text.lines() {
                    known.is_asked = false;
                    return;
                }

                (known.text.clone(), at, known.marks[at].clone())
            };

            if Arc::strong_count(&self.0) == 1 {
                return;
            }

            let lines = at * LINES_BETWEEN_MARKS..(at + 1) * LINES_BETWEEN_MARKS;
            let next = lines.end;

            each_line(&text, lines, |_, written, is_whole| {
                scan_a_line(language, &mut state, (written, is_whole), None);
            });

            let mut known = self.0.known.lock();

            if known.marks.len() == at + 1
                && known.text.alike_from_the_start(&text) >= text.line_start(next)
            {
                known.marks.push(state);
            }
        }
    }
}

impl fmt::Debug for Colouring {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_tuple("Colouring")
            .field(&self.language())
            .finish()
    }
}

fn scan_a_line(
    language: Language,
    state: &mut State,
    (written, is_whole): (&str, bool),
    spans: Option<&mut Vec<Span>>,
) {
    if is_whole {
        scan(language, state, written, spans);
    } else if spans.is_some() {
        scan(language, &mut state.clone(), written, spans);
    }
}

fn each_line(text: &Rope, lines: Range<usize>, mut done: impl FnMut(usize, &str, bool)) {
    let last = lines.end.min(text.lines());
    let mut line = lines.start;

    if line >= last {
        return;
    }

    let mut at = text.line_start(line);
    let mut held = String::new();

    while line < last {
        let (chunk, starts) = text.chunk_at(at);

        let rest = &chunk[at - starts..];
        let found = rest.find('\n');

        let length = found.unwrap_or(rest.len());
        let room = LONGEST_LINE - held.len();

        let goes_on = found.is_none() && length <= room && at + length < text.len();

        held.push_str(&rest[..rest.floor_char_boundary(length.min(room))]);

        if goes_on {
            at += length;
            continue;
        }

        let written = held.strip_suffix('\r').unwrap_or(&held);

        done(line, written, length <= room);
        held.clear();
        line += 1;

        match found {
            Some(end) if end <= room => at += end + 1,
            _ if line < last => at = text.line_start(line),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        time::{Duration, Instant},
    };

    use vde_document::Rope;

    use super::{Colouring, LINES_BETWEEN_MARKS, LONGEST_LINE, each_line};
    use crate::{
        language::Language,
        scan::{Span, State, scan},
    };

    fn whole(language: Language, text: &Rope) -> Vec<Vec<Span>> {
        let mut state = State::default();

        text.slice(0..text.len())
            .split('\n')
            .map(|line| {
                let line = line.strip_suffix('\r').unwrap_or(line);
                let mut spans = Vec::new();
                let shown = &line[..line.floor_char_boundary(LONGEST_LINE)];

                if shown.len() == line.len() {
                    scan(language, &mut state, shown, Some(&mut spans));
                } else {
                    scan(language, &mut state.clone(), shown, Some(&mut spans));
                }

                spans
            })
            .collect()
    }

    fn counted(language: Language) -> (Colouring, Arc<AtomicUsize>) {
        let asked = Arc::new(AtomicUsize::new(0));
        let counts = Arc::clone(&asked);
        let colouring = Colouring::new(language, move |_| {
            counts.fetch_add(1, Ordering::Relaxed);
        });

        (colouring, asked)
    }

    fn drawn(seed: &mut u64, below: usize) -> usize {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        (*seed % below.max(1) as u64) as usize
    }

    #[test]
    fn lines_are_read_one_by_one_however_long_they_are() {
        let long = "x".repeat(3 * LONGEST_LINE);
        let text = Rope::from(&*format!("one\r\n\ntwo {}\n{long}\nlast", "y".repeat(3000)));
        let mut found = Vec::new();

        each_line(&text, 0..100, |line, written, is_whole| {
            found.push((line, written.len(), is_whole));
        });

        assert_eq!(
            found,
            [
                (0, 3, true),
                (1, 0, true),
                (2, 3004, true),
                (3, LONGEST_LINE, false),
                (4, 4, true),
            ]
        );

        let ends_in_a_break = Rope::from("a\n");
        let mut found = Vec::new();

        each_line(&ends_in_a_break, 1..2, |line, written, _| {
            found.push((line, written.to_owned()));
        });

        assert_eq!(found, [(1, String::new())]);
    }

    #[test]
    fn what_is_coloured_bit_by_bit_is_what_is_coloured_anew_whatever_was_changed() {
        const PIECES: [&str; 14] = [
            "/*",
            "*/",
            "\"",
            "'",
            "\n",
            "\n\n",
            "fn f() {}",
            "//",
            "r#\"",
            "\"#",
            " word ",
            "```",
            "${",
            "<!--",
        ];

        for language in [
            Language::Rust,
            Language::Shell,
            Language::Markdown,
            Language::Html,
        ] {
            let mut seed = 0xc010_u64 + language as u64;
            let mut text = Rope::from(&*"let a = 1; // one\n\"two\"\n".repeat(700));
            let (colouring, _) = counted(language);

            for round in 0..150 {
                let start = text.floor_to_a_letter(drawn(&mut seed, text.len() + 1));
                let end = text.floor_to_a_letter(start + drawn(&mut seed, 40));
                let put = PIECES[drawn(&mut seed, PIECES.len())].repeat(1 + drawn(&mut seed, 3));

                text = text.replaced(start..end, &put);

                let first = drawn(&mut seed, text.lines());
                let lines = first..(first + 40).min(text.lines());
                let mut seen = colouring.lines(&text, lines.clone());

                if seen != whole(language, &text)[lines.clone()] {
                    colouring.clone().catch_up();
                    seen = colouring.lines(&text, lines.clone());
                }

                assert_eq!(seen, whole(language, &text)[lines], "{language:?} {round}");
            }
        }
    }

    #[test]
    fn a_far_jump_is_not_waited_for_and_is_right_once_it_was_caught_up_with() {
        let mut source = "/*\n".to_owned();

        source.push_str(&"still the comment\n".repeat(40_000));
        source.push_str("*/\nlet after = 1;\n");

        let text = Rope::from(&*source);
        let (colouring, asked) = counted(Language::Rust);
        let far = 30_000..30_005;
        let truth = whole(Language::Rust, &text);

        let guessed = colouring.lines(&text, far.clone());

        assert_eq!(asked.load(Ordering::Relaxed), 1);
        assert!(guessed.iter().all(Vec::is_empty), "{guessed:?}");

        colouring.lines(&text, far.clone());

        assert_eq!(asked.load(Ordering::Relaxed), 1);

        colouring.clone().catch_up();

        assert_eq!(colouring.lines(&text, far.clone()), truth[far.clone()]);
        assert_eq!(asked.load(Ordering::Relaxed), 1);

        let edited = text.replaced(3..3, "x");

        assert_eq!(
            colouring.lines(&edited, 0..5),
            whole(Language::Rust, &edited)[0..5]
        );

        colouring.lines(&edited, far.clone());

        assert_eq!(asked.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn long_lines_before_what_is_shown_are_not_asked_for_over_and_over() {
        let line = format!("let a = \"{}\";\n", "y".repeat(4000));
        let text = Rope::from(&*line.repeat(2 * LINES_BETWEEN_MARKS));
        let (colouring, asked) = counted(Language::Rust);
        let shown = 400..405;

        colouring.lines(&text, shown.clone());
        colouring.clone().catch_up();

        let seen = colouring.lines(&text, shown.clone());
        let before = asked.load(Ordering::Relaxed);

        colouring.lines(&text, shown.clone());

        assert_eq!(asked.load(Ordering::Relaxed), before);
        assert_eq!(seen, whole(Language::Rust, &text)[shown]);
    }

    #[test]
    fn a_key_and_a_scroll_in_a_large_file_cost_no_more_than_in_a_small_one() {
        const ENOUGH: Duration = Duration::from_millis(100);

        let line = "    let value = call(\"text\", 42); // and a comment\n";
        let mut text = Rope::from(&*line.repeat(200_000));
        let (colouring, _) = counted(Language::Rust);
        let middle = 100_000..100_050;

        colouring.lines(&text, middle.clone());
        colouring.clone().catch_up();
        colouring.lines(&text, middle.clone());

        let started = Instant::now();

        for round in 0..20 {
            let at = text.line_start(middle.start + 10) + 4;

            text = text.replaced(at..at, "x");
            colouring.lines(&text, middle.start + round..middle.end + round);
        }

        assert!(started.elapsed() < ENOUGH * 10, "{:?}", started.elapsed());

        let started = Instant::now();

        colouring.lines(&text, 199_900..199_950);

        assert!(started.elapsed() < ENOUGH, "{:?}", started.elapsed());

        let single = Rope::from(&*"[1, \"two\", 3], ".repeat(200_000));
        let (colouring, _) = counted(Language::Json);
        let started = Instant::now();

        for _ in 0..20 {
            colouring.lines(&single, 0..1);
        }

        assert!(started.elapsed() < ENOUGH * 10, "{:?}", started.elapsed());
    }
}
