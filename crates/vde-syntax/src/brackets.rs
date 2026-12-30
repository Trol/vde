use std::ops::Range;

use vde_document::Rope;

use crate::scan::{Kind, Span};

const PAIRS: [(u8, u8); 3] = [(b'(', b')'), (b'[', b']'), (b'{', b'}')];

pub fn is_in_prose(spans: &[Span], at: usize) -> bool {
    let first = spans.partition_point(|span| span.end <= at);

    spans.get(first).is_some_and(|span| {
        span.start <= at && matches!(span.kind, Kind::Comment | Kind::String | Kind::Escape)
    })
}

pub fn matching_bracket(
    text: &Rope,
    head: usize,
    shown: &[Range<usize>],
    is_in_prose: impl Fn(usize) -> bool,
) -> Option<(usize, usize)> {
    let found = [Some(head), head.checked_sub(1)]
        .into_iter()
        .flatten()
        .find_map(|at| {
            let row = shown.iter().position(|row| row.contains(&at))?;
            let byte = text.byte(at)?;
            let pair = PAIRS
                .iter()
                .find(|(open, close)| byte == *open || byte == *close)?;

            Some((at, row, byte, *pair))
        });
    let (at, row, byte, (open, close)) = found?;

    let is_forwards = byte == open;
    let is_of_prose = is_in_prose(at);
    let other = if is_forwards { close } else { open };
    let mut depth = 0_usize;

    let mut partner_in = |range: Range<usize>| {
        let held = text.slice(range.clone());
        let bytes = held.bytes().enumerate();
        let mut meet = |(place, found): (usize, u8)| {
            let here = range.start + place;

            if found != byte && found != other || is_in_prose(here) != is_of_prose {
                return None;
            }

            if found == byte {
                depth += 1;
            } else if depth == 0 {
                return Some(here);
            } else {
                depth -= 1;
            }

            None
        };

        if is_forwards {
            bytes.into_iter().find_map(&mut meet)
        } else {
            bytes.rev().find_map(&mut meet)
        }
    };

    let partner = if is_forwards {
        partner_in(at + 1..shown[row].end)
            .or_else(|| shown[row + 1..].iter().cloned().find_map(&mut partner_in))
    } else {
        partner_in(shown[row].start..at)
            .or_else(|| shown[..row].iter().rev().cloned().find_map(&mut partner_in))
    };

    partner.map(|partner| (at, partner))
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use vde_document::Rope;

    use super::{is_in_prose, matching_bracket};
    use crate::{
        language::Language,
        scan::{State, scan},
    };

    fn matched(source: &str, head: usize) -> Option<(usize, usize)> {
        let text = Rope::from(source);
        let shown: Vec<Range<usize>> = (0..text.lines())
            .map(|line| text.line_start(line)..text.line_end(line))
            .collect();
        let mut state = State::default();

        let spans: Vec<_> = shown
            .iter()
            .map(|line| {
                let mut spans = Vec::new();

                scan(
                    Language::Rust,
                    &mut state,
                    &text.slice(line.clone()),
                    Some(&mut spans),
                );
                spans
            })
            .collect();

        matching_bracket(&text, head, &shown, |at| {
            let line = text.line_of(at);

            is_in_prose(&spans[line], at - text.line_start(line))
        })
    }

    #[test]
    fn a_bracket_at_the_cursor_finds_its_partner_and_passes_what_is_prose() {
        let source = "f({\n  \")\" // }\n  [x]\n})";

        assert_eq!(matched(source, 1), Some((1, source.len() - 1)));
        assert_eq!(matched(source, source.len()), Some((source.len() - 1, 1)));
        assert_eq!(matched(source, 2), Some((2, source.len() - 2)));
        assert_eq!(
            matched(source, source.len() - 2),
            Some((source.len() - 2, 2))
        );
        assert_eq!(matched("(a(b)c)", 4), Some((4, 2)));
        assert_eq!(matched("\"(a)\"", 1), Some((1, 3)));
        assert_eq!(matched("(\"a)\"", 0), None);
        assert_eq!(matched("abc", 1), None);
        assert_eq!(matched("", 0), None);
    }
}
