use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

pub fn folded(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());

    if text.is_ascii() {
        for letter in text.chars().filter(|letter| !is_silent(*letter)) {
            folded.push(letter.to_ascii_lowercase());
        }

        return folded;
    }

    for letter in text
        .nfd()
        .flat_map(char::to_lowercase)
        .filter(|letter| !is_silent(*letter))
    {
        match letter {
            'ß' => folded.push_str("ss"),
            'æ' => folded.push_str("ae"),
            'œ' => folded.push_str("oe"),
            _ => folded.push(as_typed(letter)),
        }
    }

    folded
}

pub fn words_of(folded: &str) -> impl Iterator<Item = &str> {
    folded
        .split(|letter| !is_of_a_word(letter))
        .filter(|word| !word.is_empty())
}

pub(crate) fn is_of_a_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '+'
}

fn is_silent(letter: char) -> bool {
    matches!(
        letter,
        '\'' | '’' | 'ʼ' | 'ـ' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2066}'..='\u{2069}'
    ) || is_combining_mark(letter)
}

fn as_typed(letter: char) -> char {
    const ARABIC_ZERO: u32 = '٠' as u32;

    match letter {
        'ł' | 'ŀ' => 'l',
        'ø' => 'o',
        'đ' | 'ð' => 'd',
        'ħ' => 'h',
        'ŧ' => 't',
        'ı' => 'i',
        'ŋ' => 'n',
        'ə' => 'e',
        'þ' => 't',
        'ى' => 'ي',
        'ة' => 'ه',
        'ٱ' => 'ا',
        '٠'..='٩' => char::from_digit(u32::from(letter) - ARABIC_ZERO, 10).unwrap_or(letter),
        _ => letter,
    }
}

#[cfg(test)]
mod tests {
    use super::{folded, words_of};

    #[test]
    fn case_and_accents_do_not_matter() {
        for (written, typed) in [
            ("Grüße", "grusse"),
            ("GRUẞE", "grusse"),
            ("Żółw łódź", "zolw lodz"),
            ("İstanbul", "istanbul"),
            ("woman’s hat", "womans hat"),
        ] {
            assert_eq!(folded(written), typed);
        }
    }

    #[test]
    fn arabic_is_read_with_and_without_its_marks() {
        assert_eq!(folded("قَلْبٌ"), folded("قلب"));
        assert_eq!(folded("أحمر"), folded("احمر"));
        assert_eq!(folded("إشارة"), folded("اشاره"));
        assert_eq!(folded("قـــلب"), folded("قلب"));
        assert_eq!(folded("١٢:٣٠"), "12:30");
    }

    #[test]
    fn words_end_at_whatever_is_no_letter_or_digit() {
        let words: Vec<&str> = words_of("flag: smiling face, heart-eyes +1").collect();

        assert_eq!(words, ["flag", "smiling", "face", "heart", "eyes", "+1"]);
    }
}
