use std::{iter, ops::Range};

use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete};

use crate::rope::Rope;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    Space,
    Word,
    Mark,
}

impl Class {
    fn of(letter: char) -> Self {
        if letter.is_whitespace() {
            Self::Space
        } else if letter.is_alphanumeric() || letter == '_' {
            Self::Word
        } else {
            Self::Mark
        }
    }
}

impl Rope {
    pub fn next_letter(&self, at: usize) -> usize {
        if at >= self.len() {
            return self.len();
        }

        let mut cursor = GraphemeCursor::new(at, self.len(), true);
        let (mut chunk, mut start) = self.chunk_at(at);

        loop {
            match cursor.next_boundary(chunk, start) {
                Ok(found) => return found.unwrap_or(self.len()),

                Err(GraphemeIncomplete::NextChunk) => {
                    (chunk, start) = self.chunk_at(start + chunk.len());
                }

                Err(GraphemeIncomplete::PreContext(end)) => self.tell_the_context(&mut cursor, end),
                Err(_) => return self.floor_to_a_letter(at + 1),
            }
        }
    }

    pub fn previous_letter(&self, at: usize) -> usize {
        if at == 0 {
            return 0;
        }

        let at = at.min(self.len());
        let mut cursor = GraphemeCursor::new(at, self.len(), true);
        let (mut chunk, mut start) = self.chunk_at(at - 1);

        loop {
            match cursor.prev_boundary(chunk, start) {
                Ok(found) => return found.unwrap_or(0),

                Err(GraphemeIncomplete::PrevChunk) => {
                    (chunk, start) = self.chunk_at(start.saturating_sub(1));
                }

                Err(GraphemeIncomplete::PreContext(end)) => self.tell_the_context(&mut cursor, end),
                Err(_) => return self.floor_to_a_letter(at - 1),
            }
        }
    }

    pub fn is_between_letters(&self, at: usize) -> bool {
        if at == 0 || at >= self.len() {
            return at <= self.len();
        }

        if self.floor_to_a_letter(at) != at {
            return false;
        }

        let mut cursor = GraphemeCursor::new(at, self.len(), true);
        let (chunk, start) = self.chunk_at(at);

        loop {
            match cursor.is_boundary(chunk, start) {
                Ok(is_boundary) => return is_boundary,
                Err(GraphemeIncomplete::PreContext(end)) => self.tell_the_context(&mut cursor, end),
                Err(_) => return true,
            }
        }
    }

    pub fn floor_to_a_shown_letter(&self, at: usize) -> usize {
        let at = self.floor_to_a_letter(at);

        if self.is_between_letters(at) {
            at
        } else {
            self.previous_letter(at)
        }
    }

    fn tell_the_context(&self, cursor: &mut GraphemeCursor, end: usize) {
        let (chunk, start) = self.chunk_at(end - 1);

        cursor.provide_context(&chunk[..end - start], start);
    }

    pub(crate) fn letters_from(&self, at: usize) -> impl Iterator<Item = char> {
        self.chunks(at..self.len()).flat_map(str::chars)
    }

    pub(crate) fn letters_before(&self, at: usize) -> impl Iterator<Item = char> {
        let mut end = at.min(self.len());

        iter::from_fn(move || {
            if end == 0 {
                return None;
            }

            let (chunk, start) = self.chunk_at(end - 1);

            let piece = &chunk[..end - start];

            end = start;
            Some(piece.chars().rev())
        })
        .flatten()
    }

    pub fn next_word(&self, at: usize) -> usize {
        let mut found = at;
        let mut class = None;

        for letter in self.letters_from(at) {
            let is_a_break = matches!(letter, '\n' | '\r');

            match (class, Class::of(letter)) {
                _ if is_a_break && found == at => return self.next_letter(at),
                _ if is_a_break => break,
                (None, Class::Space) => {}
                (None, next) => class = Some(next),
                (Some(class), next) if class != next => break,
                _ => {}
            }

            found += letter.len_utf8();
        }

        found
    }

    pub fn previous_word(&self, at: usize) -> usize {
        let mut found = at.min(self.len());
        let mut class = None;

        for letter in self.letters_before(found) {
            let is_a_break = matches!(letter, '\n' | '\r');

            match (class, Class::of(letter)) {
                _ if is_a_break && found == at => return self.previous_letter(at),
                _ if is_a_break => break,
                (None, Class::Space) => {}
                (None, next) => class = Some(next),
                (Some(class), next) if class != next => break,
                _ => {}
            }

            found -= letter.len_utf8();
        }

        found
    }

    pub fn word_at(&self, at: usize) -> Range<usize> {
        let at = self.floor_to_a_letter(at);
        let is_a_break = |letter: &char| matches!(letter, '\n' | '\r');

        let ahead = self
            .letters_from(at)
            .next()
            .filter(|letter| !is_a_break(letter));
        let behind = self
            .letters_before(at)
            .next()
            .filter(|letter| !is_a_break(letter));

        let Some(class) = ahead.or(behind).map(Class::of) else {
            return at..at;
        };

        let is_of_it = |letter: &char| Class::of(*letter) == class && !is_a_break(letter);
        let before: usize = self
            .letters_before(at)
            .take_while(is_of_it)
            .map(char::len_utf8)
            .sum();
        let after: usize = self
            .letters_from(at)
            .take_while(is_of_it)
            .map(char::len_utf8)
            .sum();

        at - before..at + after
    }

    pub fn line_at(&self, at: usize) -> Range<usize> {
        let line = self.line_of(at);

        self.line_start(line)..self.line_start(line + 1)
    }

    pub fn start_of_the_text_in(&self, line: usize) -> usize {
        let start = self.line_start(line);
        let blank: usize = self
            .letters_from(start)
            .take_while(|letter| matches!(letter, ' ' | '\t'))
            .map(char::len_utf8)
            .sum();

        start + blank
    }
}

#[cfg(test)]
mod tests {
    use crate::rope::Rope;

    fn steps(rope: &Rope, step: impl Fn(&Rope, usize) -> usize, from: usize) -> Vec<usize> {
        let mut at = from;
        let mut found = Vec::new();

        loop {
            let next = step(rope, at);

            if next == at {
                return found;
            }

            found.push(next);
            at = next;
        }
    }

    #[test]
    fn a_letter_as_it_is_seen_is_passed_whole() {
        let family = "👨\u{200d}👩\u{200d}👧";
        let text = format!("e\u{301}{family}\r\n🇮🇹🇯🇵x");
        let rope = Rope::from(&*text);
        let wanted = [
            3,
            3 + family.len(),
            5 + family.len(),
            13 + family.len(),
            21 + family.len(),
            22 + family.len(),
        ];

        assert_eq!(steps(&rope, Rope::next_letter, 0), wanted);

        let mut back: Vec<usize> = steps(&rope, Rope::previous_letter, text.len());

        back.reverse();

        assert_eq!(back, [&[0][..], &wanted[..5]].concat());
        assert!(!rope.is_between_letters(1));
        assert_eq!(rope.floor_to_a_shown_letter(2), 0);
    }

    #[test]
    fn letters_are_passed_whole_across_the_pieces_of_a_rope() {
        let flags = "🇮🇹".repeat(3000);
        let rope = Rope::from(&*flags);
        let forward = steps(&rope, Rope::next_letter, 0);

        assert_eq!(forward.len(), 3000);
        assert!(forward.iter().all(|at| at % 8 == 0));
        assert_eq!(steps(&rope, Rope::previous_letter, flags.len()).len(), 3000);
    }

    #[test]
    fn words_are_passed_one_at_a_time_and_lines_are_not_skipped() {
        let rope = Rope::from("one  two_2, three\n\n  four");

        assert_eq!(
            steps(&rope, Rope::next_word, 0),
            [3, 10, 11, 17, 18, 19, 25]
        );
        assert_eq!(
            steps(&rope, Rope::previous_word, rope.len()),
            [21, 19, 18, 17, 12, 10, 5, 0]
        );
        assert_eq!(rope.word_at(7), 5..10);
        assert_eq!(rope.word_at(3), 3..5);
        assert_eq!(rope.word_at(17), 12..17);
        assert_eq!(rope.word_at(18), 18..18);
        assert_eq!(rope.line_at(21), 19..25);
        assert_eq!(rope.line_at(3), 0..18);
        assert_eq!(rope.start_of_the_text_in(2), 21);
    }
}
