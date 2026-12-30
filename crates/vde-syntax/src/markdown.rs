use crate::{
    code,
    cursor::{Cursor, is_of_a_word},
    language::Language,
    scan::{Frame, Kind, push, within},
};

pub(crate) fn scan(cursor: &mut Cursor<'_>, frames: &mut Vec<Frame>, base: usize) {
    if let Some(&Frame::Fence { mark, length }) = frames.get(base) {
        fenced(cursor, frames, base, (mark, length));
        return;
    }

    let is_within_a_comment = frames.len() > base;

    if !is_within_a_comment && block(cursor, frames) {
        return;
    }

    while !cursor.is_done() {
        if frames.len() > base {
            code::until(cursor, frames);
        } else {
            inline(cursor, frames);
        }
    }
}

fn fenced(
    cursor: &mut Cursor<'_>,
    frames: &mut Vec<Frame>,
    base: usize,
    (mark, length): (u8, usize),
) {
    let written = cursor.rest().trim();
    let closes = written.len() >= length && written.bytes().all(|byte| byte == mark);

    if closes {
        frames.truncate(base);
        cursor.paint_rest(Kind::Attribute);
        return;
    }

    match frames.get(base + 1) {
        Some(&Frame::Inside(language)) => within(language, cursor, frames, base + 2),
        _ => cursor.paint_rest(Kind::String),
    }
}

fn opens_a_fence(cursor: &mut Cursor<'_>, frames: &mut Vec<Frame>) -> bool {
    let rest = cursor.rest();
    let Some(mark) = rest
        .bytes()
        .next()
        .filter(|mark| matches!(mark, b'`' | b'~'))
    else {
        return false;
    };

    let length = rest.bytes().take_while(|byte| *byte == mark).count();
    let said = rest[length..].trim();

    if length < 3 || mark == b'`' && said.contains('`') {
        return false;
    }

    push(frames, Frame::Fence { mark, length });

    if let Some(language) = Language::of_a_fence(said).filter(|said| *said != Language::Markdown) {
        push(frames, Frame::Inside(language));
    }

    cursor.paint_rest(Kind::Attribute);
    true
}

fn block(cursor: &mut Cursor<'_>, frames: &mut Vec<Frame>) -> bool {
    cursor.skip_blanks();

    if opens_a_fence(cursor, frames) {
        return true;
    }

    let rest = cursor.rest();
    let level = rest.len() - rest.trim_start_matches('#').len();

    let is_a_heading =
        (1..=6).contains(&level) && rest[level..].chars().next().is_none_or(char::is_whitespace);
    let written = rest.trim_end();
    let is_an_underline = !written.is_empty() && written.chars().all(|letter| letter == '=');

    if is_a_heading || is_an_underline {
        cursor.paint_rest(Kind::Heading);
        return true;
    }

    let is_a_break = ['*', '_', '-'].into_iter().any(|mark| {
        let mut marks = written.chars().filter(|letter| !letter.is_whitespace());

        marks.clone().count() > 2 && marks.all(|letter| letter == mark)
    });

    if is_a_break {
        cursor.paint_rest(Kind::Operator);
        return true;
    }

    while cursor.byte() == Some(b'>') {
        cursor.paint_next(1, Kind::Comment);
        cursor.skip_blanks();
    }

    let rest = cursor.rest();
    let digits = rest.len()
        - rest
            .trim_start_matches(|letter: char| letter.is_ascii_digit())
            .len();

    let marker = if rest.starts_with(['-', '*', '+']) {
        1
    } else if digits > 0 && rest[digits..].starts_with(['.', ')']) {
        digits + 1
    } else {
        0
    };

    if marker > 0
        && rest[marker..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace)
    {
        cursor.paint_next(marker, Kind::Keyword);
        cursor.skip_blanks();

        if ["[ ] ", "[x] ", "[X] "]
            .iter()
            .any(|task| cursor.starts_with(task))
        {
            cursor.paint_next(3, Kind::Constant);
        }
    }

    false
}

fn length_of_a_bracket(text: &str, opener: u8, closer: u8) -> Option<usize> {
    let mut depth = 0;
    let mut is_escaped = false;

    text.bytes()
        .position(|byte| {
            if std::mem::take(&mut is_escaped) {
                return false;
            }

            is_escaped = byte == b'\\';

            if byte == opener {
                depth += 1;
            } else if byte == closer {
                depth -= 1;
            }

            byte == closer && depth == 0
        })
        .map(|at| at + 1)
}

fn link(cursor: &mut Cursor<'_>) -> bool {
    let image = usize::from(cursor.byte() == Some(b'!'));
    let rest = &cursor.rest()[image..];

    if !rest.starts_with('[') {
        return false;
    }

    let Some(text) = length_of_a_bracket(rest, b'[', b']') else {
        return false;
    };
    let after = &rest[text..];

    let target = if after.starts_with('(') {
        length_of_a_bracket(after, b'(', b')').map(|length| (length, Kind::String))
    } else if after.starts_with('[') {
        length_of_a_bracket(after, b'[', b']').map(|length| (length, Kind::Link))
    } else if after.starts_with(':') && cursor.is_first_of_the_line() {
        Some((after.len(), Kind::String))
    } else {
        None
    };
    let Some((length, kind)) = target else {
        return false;
    };

    cursor.paint_next(image + text, Kind::Link);
    cursor.paint_next(length, kind);
    true
}

fn emphasis(cursor: &mut Cursor<'_>) -> bool {
    let rest = cursor.rest();
    let Some(mark) = rest.chars().next().filter(|mark| matches!(mark, '*' | '_')) else {
        return false;
    };

    let length = if rest[1..].starts_with(mark) { 2 } else { 1 };
    let marks = &rest[..length];
    let inner = &rest[length..];
    let may_open = !inner.starts_with(char::is_whitespace)
        && !(mark == '_' && cursor.line[..cursor.at].ends_with(is_of_a_word));

    if !may_open {
        cursor.at += length;
        return true;
    }

    let closes = inner.match_indices(marks).find(|(at, _)| {
        *at > 0
            && !inner[..*at].ends_with(char::is_whitespace)
            && !(mark == '_' && inner[at + length..].starts_with(is_of_a_word))
    });

    match closes {
        Some((at, _)) => cursor.paint_next(at + 2 * length, Kind::Emphasis),
        None => cursor.at += length,
    }

    true
}

fn inline(cursor: &mut Cursor<'_>, frames: &mut Vec<Frame>) {
    let rest = cursor.rest();

    if rest.starts_with('\\') && rest[1..].starts_with(|letter: char| letter.is_ascii_punctuation())
    {
        cursor.paint_next(2, Kind::Escape);
    } else if rest.starts_with('`') {
        let length = rest.len() - rest.trim_start_matches('`').len();
        let closes = rest[length..]
            .match_indices(&rest[..length])
            .find(|(at, found)| {
                let around = &rest[length..];

                !around[..*at].ends_with('`') && !around[at + found.len()..].starts_with('`')
            });

        match closes {
            Some((at, _)) => cursor.paint_next(at + 2 * length, Kind::String),
            None => cursor.at += length,
        }
    } else if rest.starts_with("<!--") {
        push(
            frames,
            Frame::Until {
                end: "-->".into(),
                kind: Kind::Comment,
            },
        );
        cursor.paint_next(4, Kind::Comment);
    } else if rest.starts_with("<http") || rest.starts_with("<mailto:") {
        match rest.find('>') {
            Some(end) => cursor.paint_next(end + 1, Kind::Link),
            None => cursor.at += 1,
        }
    } else if (rest.starts_with("http://") || rest.starts_with("https://"))
        && !cursor.line[..cursor.at].ends_with(is_of_a_word)
    {
        let end = rest
            .find(|letter: char| letter.is_whitespace() || matches!(letter, ')' | '>' | ']'))
            .unwrap_or(rest.len());

        cursor.paint_next(end, Kind::Link);
    } else if rest.starts_with('|') {
        cursor.paint_next(1, Kind::Operator);
    } else if !link(cursor) && !emphasis(cursor) {
        cursor.skip_letter();
    }
}
