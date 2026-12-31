use unicode_width::UnicodeWidthChar;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LetterSpan {
    pub start: usize,
    pub end: usize,
    pub left: f32,
    pub right: f32,
    pub is_leftward: bool,
}

pub fn columns(letter: char) -> usize {
    match letter {
        '\u{1f3fb}'..='\u{1f3ff}' => 0,
        '\u{fe0f}' => 1,
        letter => letter.width().unwrap_or(0),
    }
}

#[cfg(test)]
mod tests {
    use super::columns;

    #[test]
    fn an_emoji_takes_two_columns_whatever_it_is_made_of() {
        for emoji in ["😀", "❤\u{fe0f}", "👋\u{1f3fd}", "🇵🇱", "1\u{fe0f}\u{20e3}"] {
            assert_eq!(emoji.chars().map(columns).sum::<usize>(), 2, "{emoji}");
        }
    }
}
