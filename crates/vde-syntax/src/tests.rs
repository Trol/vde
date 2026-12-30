fn painted(language: crate::Language, source: &str) -> Vec<(crate::Kind, String)> {
    let mut state = crate::State::default();
    let mut found = Vec::new();

    for line in source.split('\n') {
        let mut spans = Vec::new();

        crate::scan(language, &mut state, line, Some(&mut spans));

        let mut reached = 0;

        for span in spans {
            assert!(
                reached <= span.start && span.start < span.end,
                "{language:?} {line}"
            );

            reached = span.end;

            if span.kind != crate::Kind::Operator {
                found.push((span.kind, line[span.start..span.end].to_owned()));
            }
        }

        assert!(reached <= line.len(), "{language:?} {line}");
    }

    found
}

mod languages;

use crate::{Kind, Language};

#[test]
fn any_text_at_all_is_read_in_every_language_without_falling_over() {
    const PIECES: [&str; 40] = [
        "\"", "'", "`", "/*", "*/", "//", "#", "${", "$(", "}", ")", "{", "(", "<", ">", "<<EOF",
        "EOF", "\n", "\\", "漢", "é", " ", "a", "1", ".", ":", "=", "-", "[[", "]]", "<!--", "```",
        "r#", "@\"", "%w[", "<?php", "?>", "<script>", "|", "$",
    ];

    let mut seed = 0x0dd_u64;

    for language in Language::ALL.into_iter().chain([Language::Plain]) {
        for _ in 0..200 {
            let source: String = (0..60)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    PIECES[(seed % PIECES.len() as u64) as usize]
                })
                .collect();

            painted(language, &source);
        }
    }
}

#[test]
fn plain_text_has_no_colours() {
    assert_eq!(painted(Language::Plain, "fn \"x\" 1 // y"), []);
    assert_eq!(painted(Language::Rust, "plain_name"), []);
    assert_eq!(
        painted(Language::Rust, "fn"),
        [(Kind::Keyword, "fn".to_owned())]
    );
}
