use crate::{
    code::variable,
    cursor::{Cursor, is_of_a_word},
    language::Language,
    scan::{Frame, Kind, push},
    shell,
};

const CONTINUED: Frame = Frame::Continued { kind: None };

fn goes_on(frames: &mut Vec<Frame>, base: usize) -> bool {
    let goes_on = frames.len() > base && frames.last() == Some(&CONTINUED);

    if goes_on {
        frames.pop();
    }

    goes_on
}

pub(crate) fn dockerfile(cursor: &mut Cursor<'_>, frames: &mut Vec<Frame>, base: usize) {
    const INSTRUCTIONS: [&str; 18] = [
        "ADD",
        "ARG",
        "CMD",
        "COPY",
        "ENTRYPOINT",
        "ENV",
        "EXPOSE",
        "FROM",
        "HEALTHCHECK",
        "LABEL",
        "MAINTAINER",
        "ONBUILD",
        "RUN",
        "SHELL",
        "STOPSIGNAL",
        "USER",
        "VOLUME",
        "WORKDIR",
    ];

    let is_continued = goes_on(frames, base);
    let mut runs = is_continued;

    if frames.len() == base {
        cursor.skip_blanks();

        if cursor.byte() == Some(b'#') {
            cursor.paint_rest(Kind::Comment);

            if is_continued {
                push(frames, CONTINUED);
            }

            return;
        }

        if !is_continued {
            let from = cursor.at;
            let word = cursor.skip_while(is_of_a_word).to_ascii_uppercase();

            if INSTRUCTIONS.binary_search(&word.as_str()).is_ok() {
                cursor.paint(from, Kind::Keyword);
            }

            runs = matches!(word.as_str(), "RUN" | "CMD" | "ENTRYPOINT" | "HEALTHCHECK");
        }
    }

    shell::scan_from(Language::Shell, cursor, frames, base, runs);

    if cursor.line.ends_with('\\') {
        push(frames, CONTINUED);
    }
}

fn expansion(cursor: &mut Cursor<'_>) {
    let (opener, closer) = match cursor.ahead(1) {
        Some(b'(') => (b'(', b')'),
        Some(b'{') => (b'{', b'}'),
        Some(b'$') => return cursor.paint_next(2, Kind::Escape),

        Some(b'@' | b'<' | b'^' | b'?' | b'*' | b'+' | b'|' | b'%') => {
            return cursor.paint_next(2, Kind::Constant);
        }

        _ => return variable(cursor),
    };
    let mut depth = 0;

    let end = cursor.rest().bytes().skip(2).position(|byte| {
        if byte == opener {
            depth += 1;
        } else if byte == closer {
            if depth == 0 {
                return true;
            }

            depth -= 1;
        }

        false
    });

    match end {
        Some(end) => cursor.paint_next(end + 3, Kind::Constant),
        None => cursor.paint_rest(Kind::Constant),
    }
}

fn head(cursor: &mut Cursor<'_>) {
    const DIRECTIVES: [&str; 17] = [
        "-include", "define", "else", "endef", "endif", "export", "ifdef", "ifeq", "ifndef",
        "ifneq", "include", "override", "private", "sinclude", "undefine", "unexport", "vpath",
    ];

    cursor.skip_blanks();

    let from = cursor.at;
    let rest = cursor.rest();
    let first = rest.split_whitespace().next().unwrap_or_default();

    if DIRECTIVES.binary_search(&first).is_ok() {
        cursor.paint_next(first.len(), Kind::Keyword);
        return;
    }

    let written = rest.find('#').unwrap_or(rest.len());
    let assigned = rest[..written].find('=');
    let aimed = rest[..written].find(':');

    let (length, kind) = match (assigned, aimed) {
        (Some(assigned), aimed) if aimed.is_none_or(|aimed| aimed + 1 >= assigned) => (
            rest[..assigned]
                .trim_end_matches([':', '?', '+', '!', ' ', '\t'])
                .len(),
            Kind::Key,
        ),
        (_, Some(aimed)) => (rest[..aimed].trim_end().len(), Kind::Function),
        _ => return,
    };
    let end = from + length;
    let mut painted = from;

    while cursor.at < end {
        if cursor.byte() == Some(b'$') {
            cursor.paint(painted, kind);
            expansion(cursor);
            painted = cursor.at;
        } else {
            cursor.skip_letter();
        }
    }

    cursor.paint(painted, kind);
}

pub(crate) fn makefile(cursor: &mut Cursor<'_>, frames: &mut Vec<Frame>, base: usize) {
    let is_continued = goes_on(frames, base);
    let is_of_a_recipe = cursor.line.starts_with('\t');

    if is_of_a_recipe {
        cursor.skip_blanks();

        let from = cursor.at;

        cursor.skip_while(|letter| matches!(letter, '@' | '-' | '+'));
        cursor.paint(from, Kind::Operator);
    } else if !is_continued {
        head(cursor);
    }

    while let Some(byte) = cursor.byte() {
        match byte {
            b'#' if cursor.before() != Some(b'\\') => cursor.paint_rest(Kind::Comment),
            b'$' => expansion(cursor),

            b'"' | b'\'' => {
                let end = cursor.rest()[1..].find(char::from(byte));

                match end {
                    Some(end) => cursor.paint_next(end + 2, Kind::String),
                    None => cursor.at += 1,
                }
            }

            b':' | b'=' | b'|' | b'&' | b';' | b'<' | b'>' => cursor.paint_next(1, Kind::Operator),
            _ => cursor.skip_letter(),
        }
    }

    if cursor.line.ends_with('\\') {
        push(frames, CONTINUED);
    }
}
