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

pub fn is_read_leftward(text: &str) -> Option<bool> {
    text.chars()
        .find(|letter| letter.is_alphabetic())
        .map(|letter| {
            matches!(
                u32::from(letter),
                0x0590..=0x08FF
                    | 0xFB1D..=0xFDFF
                    | 0xFE70..=0xFEFF
                    | 0x10800..=0x10FFF
                    | 0x1E800..=0x1EFFF
            )
        })
}

#[cfg(test)]
mod tests {
    use super::{columns, is_read_leftward};

    #[test]
    fn the_first_letter_says_which_way_a_text_is_read() {
        assert_eq!(is_read_leftward("12 مرحبا abc"), Some(true));
        assert_eq!(is_read_leftward("(abc) مرحبا"), Some(false));
        assert_eq!(is_read_leftward("•• 12"), None);
    }

    #[test]
    fn an_emoji_takes_two_columns_whatever_it_is_made_of() {
        for emoji in ["😀", "❤\u{fe0f}", "👋\u{1f3fd}", "🇵🇱", "1\u{fe0f}\u{20e3}"] {
            assert_eq!(emoji.chars().map(columns).sum::<usize>(), 2, "{emoji}");
        }
    }
}
