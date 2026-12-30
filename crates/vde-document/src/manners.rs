use crate::{rope::Rope, span::TabStop};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Indentation {
    pub stop: TabStop,
    pub uses_spaces: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Manners {
    pub line_comment: Option<&'static str>,
    pub block_comment: Option<(&'static str, &'static str)>,
    pub goes_in_after: &'static [char],
}

impl Indentation {
    pub fn step(self) -> String {
        if self.uses_spaces {
            " ".repeat(self.stop.columns())
        } else {
            "\t".to_owned()
        }
    }

    #[must_use]
    pub fn shown_by(text: &Rope, usual: Self) -> Self {
        const LINES_LOOKED_AT: usize = 2000;
        const BYTES_OF_A_LINE: usize = 256;

        let (mut tabs, mut spaces) = (0, 0);
        let mut steps = [0; TabStop::ALL.len()];
        let mut before = 0;

        for line in 0..text.lines().min(LINES_LOOKED_AT) {
            let start = text.line_start(line);
            let end = text.floor_to_a_letter(text.line_end(line).min(start + BYTES_OF_A_LINE));

            let begins = text.slice(start..end);

            if begins.trim().is_empty() {
                continue;
            }

            if begins.starts_with('\t') {
                tabs += 1;
                continue;
            }

            let wide = begins.len() - begins.trim_start_matches(' ').len();

            spaces += usize::from(wide >= 2);

            for stop in TabStop::ALL {
                steps[stop as usize] += usize::from(wide == before + stop.columns());
            }

            before = wide;
        }

        let most = TabStop::ALL
            .into_iter()
            .rev()
            .max_by_key(|stop| steps[*stop as usize])
            .filter(|stop| steps[*stop as usize] > 0);

        match tabs.cmp(&spaces) {
            std::cmp::Ordering::Greater => Self {
                uses_spaces: false,
                ..usual
            },
            std::cmp::Ordering::Less => Self {
                stop: most.unwrap_or(usual.stop),
                uses_spaces: true,
            },
            std::cmp::Ordering::Equal => usual,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Indentation;
    use crate::{rope::Rope, span::TabStop};

    #[test]
    fn how_a_text_is_indented_is_told_by_most_of_its_lines() {
        let usual = Indentation::default();
        let shown = |text: &str| Indentation::shown_by(&Rope::from(text), usual);
        let spaces = |stop| Indentation {
            stop,
            uses_spaces: true,
        };

        assert_eq!(shown("a\n  b\n    c\n  d\n"), spaces(TabStop::Two));
        assert_eq!(shown("a\n    b\n        c\n    d\n"), spaces(TabStop::Four));
        assert_eq!(shown("a\n        b\n        c\n"), spaces(TabStop::Eight));
        assert_eq!(shown("a\n\tb\n\t\tc\n  d\n"), usual);
        assert_eq!(
            shown("/*\n * one\n */\nfn x() {\n    y();\n}\n"),
            spaces(TabStop::Four)
        );
        assert_eq!(shown("no indented line at all\n"), usual);
        assert_eq!(shown(""), usual);

        let wide_tabs = Indentation {
            stop: TabStop::Eight,
            uses_spaces: true,
        };

        assert_eq!(
            Indentation::shown_by(&Rope::from("a\n\tb\n"), wide_tabs),
            Indentation {
                stop: TabStop::Eight,
                uses_spaces: false,
            }
        );
    }
}
