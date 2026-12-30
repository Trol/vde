use crate::{
    cursor::{Cursor, is_of_a_word},
    scan::{Frame, Kind, push},
};

fn length_of_a_string(text: &str, quote: char) -> Option<usize> {
    let mut letters = text.char_indices().peekable();
    let mut is_escaped = false;

    while let Some((at, letter)) = letters.next() {
        if std::mem::take(&mut is_escaped) {
            continue;
        }

        if quote == '"' && letter == '\\' {
            is_escaped = true;
        } else if letter == quote {
            if quote == '\'' && letters.peek().is_some_and(|(_, next)| *next == quote) {
                letters.next();
                continue;
            }

            return Some(at + 1);
        }
    }

    None
}

fn string_that_runs_on(cursor: &mut Cursor<'_>, frames: &mut Vec<Frame>, quote: char) {
    match length_of_a_string(&cursor.rest()[1..], quote) {
        Some(length) => cursor.paint_next(length + 1, Kind::String),

        None => {
            push(
                frames,
                Frame::Until {
                    end: quote.to_string().into(),
                    kind: Kind::String,
                },
            );
            cursor.paint_rest(Kind::String);
        }
    }
}

fn rest_of_a_string(cursor: &mut Cursor<'_>, frames: &mut Vec<Frame>) {
    let Some(Frame::Until { end, .. }) = frames.last() else {
        return;
    };
    let length = match &**end {
        "\"" => length_of_a_string(cursor.rest(), '"'),
        "'" => length_of_a_string(cursor.rest(), '\''),
        end => cursor.rest().find(end).map(|at| at + end.len()),
    };

    match length {
        Some(length) => {
            frames.pop();
            cursor.paint_next(length, Kind::String);
        }

        None => cursor.paint_rest(Kind::String),
    }
}

fn depth_of(frames: &[Frame], base: usize) -> u32 {
    match frames.get(base..).and_then(<[Frame]>::last) {
        Some(Frame::Nested { depth }) => *depth,
        _ => 0,
    }
}

fn nest(frames: &mut Vec<Frame>, base: usize, deeper: bool) {
    let depth = depth_of(frames, base);

    if depth > 0 {
        frames.pop();
    }

    let depth = if deeper {
        depth + 1
    } else {
        depth.saturating_sub(1)
    };

    if depth > 0 {
        push(frames, Frame::Nested { depth });
    }
}

fn is_a_number(word: &str) -> bool {
    let digits = word.trim_start_matches(['+', '-']);

    digits.starts_with(|letter: char| letter.is_ascii_digit())
        && digits
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || "_.:+-".contains(letter))
}

fn constant_or_number(word: &str) -> Option<Kind> {
    const CONSTANTS: [&str; 9] = [
        "false", "no", "null", "off", "on", "true", "yes", "~", ".inf",
    ];

    if CONSTANTS
        .iter()
        .any(|constant| word.eq_ignore_ascii_case(constant))
    {
        Some(Kind::Constant)
    } else {
        is_a_number(word).then_some(Kind::Number)
    }
}

fn key_of_yaml(cursor: &mut Cursor<'_>) -> bool {
    let rest = cursor.rest();
    let is_a_break = |after: &str| after.chars().next().is_none_or(char::is_whitespace);

    let length = match rest.chars().next() {
        Some(quote @ ('"' | '\'')) => length_of_a_string(&rest[1..], quote)
            .map(|length| length + 1)
            .filter(|length| {
                rest[*length..]
                    .trim_start()
                    .strip_prefix(':')
                    .is_some_and(is_a_break)
            }),
        Some('#' | '{' | '[' | '&' | '*' | '!' | '|' | '>') | None => None,

        Some(_) => {
            let written = &rest[..rest.find(" #").unwrap_or(rest.len())];

            written
                .match_indices(':')
                .find(|(at, _)| is_a_break(&written[at + 1..]))
                .map(|(at, _)| at)
        }
    };
    let Some(length) = length else {
        return false;
    };

    cursor.paint_next(length, Kind::Key);
    cursor.skip_blanks();
    cursor.paint_next(1, Kind::Operator);
    true
}

pub(crate) fn yaml(cursor: &mut Cursor<'_>, frames: &mut Vec<Frame>, base: usize) {
    if let Some(&Frame::Block { indent }) = frames.get(base..).and_then(<[Frame]>::last) {
        let written = cursor.line.trim_start();

        if written.is_empty() || cursor.line.len() - written.len() > indent {
            cursor.paint_rest(Kind::String);
            return;
        }

        frames.pop();
    }

    let mut column = 0;

    if matches!(
        frames.get(base..).and_then(<[Frame]>::last),
        Some(Frame::Until { .. })
    ) {
        rest_of_a_string(cursor, frames);
    } else if depth_of(frames, base) == 0 {
        cursor.skip_blanks();
        column = cursor.at;

        if cursor.starts_with("---") || cursor.starts_with("...") {
            cursor.paint_next(3, Kind::Operator);
        } else if cursor.byte() == Some(b'%') {
            cursor.paint_rest(Kind::Attribute);
        }

        while cursor.starts_with("- ") || cursor.rest() == "-" {
            column = cursor.at;
            cursor.paint_next(1, Kind::Operator);
            cursor.skip_blanks();
        }

        let before_the_key = cursor.at;

        if key_of_yaml(cursor) {
            column = before_the_key;
        }
    }

    while !cursor.is_done() {
        value_of_yaml(cursor, frames, base, column);
    }
}

fn value_of_yaml(cursor: &mut Cursor<'_>, frames: &mut Vec<Frame>, base: usize, column: usize) {
    let Some(first) = cursor.rest().chars().next() else {
        return;
    };
    let is_in_a_flow = depth_of(frames, base) > 0;
    let is_apart = cursor
        .before()
        .is_none_or(|byte| byte.is_ascii_whitespace());

    match first {
        blank if blank.is_whitespace() => {
            cursor.skip_blanks();
        }

        '#' if is_apart => cursor.paint_rest(Kind::Comment),

        '&' | '*' | '!' => {
            let from = cursor.at;
            let kind = if first == '!' {
                Kind::Type
            } else {
                Kind::Attribute
            };

            cursor.skip_while(|letter| !letter.is_whitespace() && !",[]{}".contains(letter));
            cursor.paint(from, kind);
        }

        '|' | '>' if !is_in_a_flow => {
            let said = cursor.rest()[1..]
                .trim_start_matches(|letter: char| letter.is_ascii_digit() || "+-".contains(letter))
                .trim_start();

            if said.is_empty() || said.starts_with('#') {
                push(frames, Frame::Block { indent: column });
                cursor.paint_next(1, Kind::Operator);
                cursor.skip_while(|letter| !letter.is_whitespace());
                cursor.skip_blanks();
                cursor.paint_rest(Kind::Comment);
            } else {
                cursor.paint_next(1, Kind::Operator);
            }
        }

        '"' | '\'' => string_that_runs_on(cursor, frames, first),

        '{' | '[' | '}' | ']' => {
            nest(frames, base, matches!(first, '{' | '['));
            cursor.paint_next(1, Kind::Operator);
        }

        ',' | ':' => cursor.paint_next(1, Kind::Operator),

        _ => {
            let rest = cursor.rest();
            let end = rest.find(" #").unwrap_or(rest.len());

            let end = if is_in_a_flow {
                rest[..end]
                    .find([',', '[', ']', '{', '}'])
                    .unwrap_or(end)
                    .min(rest[..end].find(": ").unwrap_or(end))
            } else {
                end
            };
            let written = rest[..end].trim_end();

            let kind = if is_in_a_flow && rest[end..].starts_with(':') {
                Some(Kind::Key)
            } else {
                constant_or_number(written)
            };

            if written.is_empty() {
                cursor.skip_letter();
            } else if let Some(kind) = kind {
                cursor.paint_next(written.len(), kind);
            } else {
                cursor.at += written.len();
            }
        }
    }
}

pub(crate) fn toml(cursor: &mut Cursor<'_>, frames: &mut Vec<Frame>, base: usize) {
    if matches!(
        frames.get(base..).and_then(<[Frame]>::last),
        Some(Frame::Until { .. })
    ) {
        rest_of_a_string(cursor, frames);
    } else if depth_of(frames, base) == 0 {
        cursor.skip_blanks();

        if cursor.byte() == Some(b'[') {
            let written = &cursor.rest()[..cursor.rest().find('#').unwrap_or(cursor.rest().len())];
            let end = written.rfind(']').map_or(written.len(), |end| end + 1);

            cursor.paint_next(end, Kind::Heading);
        } else if cursor.byte() != Some(b'#')
            && let Some(assigned) = cursor.rest().find('=')
        {
            let key = cursor.rest()[..assigned].trim_end().len();

            cursor.paint_next(key, Kind::Key);
        }
    }

    while !cursor.is_done() {
        value_of_toml(cursor, frames, base);
    }
}

fn value_of_toml(cursor: &mut Cursor<'_>, frames: &mut Vec<Frame>, base: usize) {
    let Some(first) = cursor.rest().chars().next() else {
        return;
    };
    let long = ["\"\"\"", "'''"]
        .into_iter()
        .find(|long| cursor.starts_with(long));

    if let Some(long) = long {
        push(
            frames,
            Frame::Until {
                end: long.into(),
                kind: Kind::String,
            },
        );
        cursor.paint_next(3, Kind::String);

        if !cursor.is_done() {
            rest_of_a_string(cursor, frames);
        }

        return;
    }

    match first {
        '#' => cursor.paint_rest(Kind::Comment),

        '"' | '\'' => match length_of_a_string(&cursor.rest()[1..], first) {
            Some(length) => cursor.paint_next(length + 1, Kind::String),
            None => cursor.paint_rest(Kind::String),
        },

        '[' | '{' | ']' | '}' => {
            nest(frames, base, matches!(first, '[' | '{'));
            cursor.paint_next(1, Kind::Operator);
        }

        ',' | '=' => cursor.paint_next(1, Kind::Operator),

        letter if is_of_a_word(letter) || matches!(letter, '+' | '-') => {
            let rest = cursor.rest();
            let end = rest
                .find(|letter| !(is_of_a_word(letter) || "+-.:".contains(letter)))
                .unwrap_or(rest.len());

            let word = &rest[..end];
            let is_a_key = rest[end..].trim_start().starts_with('=');

            let kind = if is_a_key {
                Some(Kind::Key)
            } else if matches!(word, "true" | "false" | "inf" | "nan" | "+inf" | "-inf") {
                Some(Kind::Constant)
            } else {
                is_a_number(word).then_some(Kind::Number)
            };

            match kind {
                Some(kind) => cursor.paint_next(end, kind),
                None => cursor.at += end,
            }
        }

        _ => cursor.skip_letter(),
    }
}

pub(crate) fn ini(cursor: &mut Cursor<'_>) {
    cursor.skip_blanks();

    match cursor.byte() {
        Some(b';' | b'#') => cursor.paint_rest(Kind::Comment),

        Some(b'[') => {
            let end = cursor
                .rest()
                .rfind(']')
                .map_or(cursor.rest().len(), |end| end + 1);

            cursor.paint_next(end, Kind::Heading);
        }

        _ => {
            if let Some(assigned) = cursor.rest().find('=') {
                let key = cursor.rest()[..assigned].trim_end().len();

                cursor.paint_next(key, Kind::Key);
                cursor.skip_blanks();
                cursor.paint_next(1, Kind::Operator);
            }
        }
    }

    while !cursor.is_done() {
        value_of_ini(cursor);
    }
}

fn value_of_ini(cursor: &mut Cursor<'_>) {
    let Some(first) = cursor.rest().chars().next() else {
        return;
    };
    let is_apart = cursor
        .before()
        .is_none_or(|byte| byte.is_ascii_whitespace());

    match first {
        blank if blank.is_whitespace() => {
            cursor.skip_blanks();
        }

        '#' | ';' if is_apart => cursor.paint_rest(Kind::Comment),

        '"' | '\'' => match cursor.rest()[1..].find(first) {
            Some(end) => cursor.paint_next(end + 2, Kind::String),
            None => cursor.at += 1,
        },

        '%' if cursor
            .ahead(1)
            .is_some_and(|byte| byte.is_ascii_alphabetic()) =>
        {
            cursor.paint_next(2, Kind::Escape);
        }

        '$' => {
            let from = cursor.at;

            cursor.at += 1;
            cursor.eats("{");
            cursor.skip_while(is_of_a_word);
            cursor.eats("}");
            cursor.paint(from, Kind::Constant);
        }

        _ => {
            let rest = cursor.rest();
            let end = rest
                .find(|letter: char| letter.is_whitespace() || "\"'%$".contains(letter))
                .unwrap_or(rest.len())
                .max(first.len_utf8());

            match constant_or_number(rest[..end].trim_end_matches([';', ','])) {
                Some(kind) => cursor.paint_next(end, kind),
                None => cursor.at += end,
            }
        }
    }
}

fn lines_of_a_hunk(said: Option<&str>) -> Option<u32> {
    let said = said?.get(1..)?;

    match said.split_once(',') {
        Some((_, count)) => count.parse().ok(),
        None => said.parse::<u32>().ok().map(|_| 1),
    }
}

pub(crate) fn diff(cursor: &mut Cursor<'_>, frames: &mut Vec<Frame>, base: usize) {
    const HEADERS: [&str; 10] = [
        "diff ",
        "index ",
        "new file",
        "deleted file",
        "rename ",
        "copy ",
        "similarity ",
        "old mode",
        "new mode",
        "Binary ",
    ];

    let hunk = match frames.get(base..).and_then(<[Frame]>::last) {
        Some(&Frame::Hunk { old, new }) => Some((old, new)),
        _ => None,
    };

    if cursor.starts_with("@@ ") {
        if hunk.is_some() {
            frames.pop();
        }

        let mut said = cursor.rest()[3..].split_whitespace();

        let old = lines_of_a_hunk(said.next());
        let new = lines_of_a_hunk(said.next());

        if let (Some(old), Some(new)) = (old, new) {
            push(frames, Frame::Hunk { old, new });
        }

        let end = cursor.rest()[2..]
            .find("@@")
            .map_or(cursor.rest().len(), |end| end + 4);

        cursor.paint_next(end, Kind::Attribute);
        cursor.at = cursor.line.len();
        return;
    }

    let first = cursor.byte();

    if let Some((old, new)) = hunk {
        frames.pop();

        let (old, new, kind) = match first {
            Some(b'+') => (old, new.saturating_sub(1), Some(Kind::Added)),
            Some(b'-') => (old.saturating_sub(1), new, Some(Kind::Removed)),
            Some(b'\\') => (old, new, Some(Kind::Comment)),
            _ => (old.saturating_sub(1), new.saturating_sub(1), None),
        };

        if old > 0 || new > 0 {
            push(frames, Frame::Hunk { old, new });
        }

        if let Some(kind) = kind {
            cursor.paint_rest(kind);
        }
    } else if cursor.starts_with("+++ ") || cursor.starts_with("--- ") {
        cursor.paint_rest(Kind::Heading);
    } else if first == Some(b'+') {
        cursor.paint_rest(Kind::Added);
    } else if first == Some(b'-') {
        cursor.paint_rest(Kind::Removed);
    } else if HEADERS.iter().any(|header| cursor.starts_with(header)) {
        cursor.paint_rest(Kind::Keyword);
    }

    cursor.at = cursor.line.len();
}
