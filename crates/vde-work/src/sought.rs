use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sought(Vec<String>);

impl Sought {
    pub fn of(typed: &str) -> Self {
        let mut words: Vec<String> = folded(typed)
            .split_whitespace()
            .map(str::to_owned)
            .collect();

        words.sort_by_key(|word| std::cmp::Reverse(word.len()));
        words.dedup();
        Self(words)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn is_in(&self, name: &str) -> bool {
        self.is_empty() || self.missing_in(name).is_empty()
    }

    pub fn missing_in(&self, name: &str) -> Vec<&str> {
        let name = folded(name);

        self.0
            .iter()
            .map(String::as_str)
            .filter(|word| !name.contains(word))
            .collect()
    }
}

pub fn folded(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }

    let mut folded = String::with_capacity(text.len());
    let mut letter_before = ' ';

    for letter in text.nfkd() {
        if is_an_accent(letter, letter_before) {
            continue;
        }

        letter_before = letter;

        for letter in letter.to_lowercase() {
            match letter {
                'ß' => folded.push_str("ss"),
                'æ' => folded.push_str("ae"),
                'œ' => folded.push_str("oe"),
                'ø' => folded.push('o'),
                'ł' => folded.push('l'),
                'đ' | 'ð' => folded.push('d'),
                'ħ' => folded.push('h'),
                'ı' => folded.push('i'),
                'ς' => folded.push('σ'),
                'ى' => folded.push('ي'),
                'ـ' => {}
                letter => folded.push(letter),
            }
        }
    }

    folded.nfc().collect()
}

fn is_an_accent(mark: char, letter_before: char) -> bool {
    const BREVE: char = '\u{306}';

    if mark == BREVE && matches!(letter_before, 'и' | 'И' | 'у' | 'У') {
        return false;
    }

    matches!(
        mark,
        '\u{300}'..='\u{36f}'
            | '\u{1ab0}'..='\u{1aff}'
            | '\u{1dc0}'..='\u{1dff}'
            | '\u{20d0}'..='\u{20ff}'
            | '\u{fe20}'..='\u{fe2f}'
            | '\u{591}'..='\u{5bd}'
            | '\u{5bf}'
            | '\u{5c1}'
            | '\u{5c2}'
            | '\u{5c4}'
            | '\u{5c5}'
            | '\u{5c7}'
            | '\u{610}'..='\u{61a}'
            | '\u{64b}'..='\u{65f}'
            | '\u{670}'
            | '\u{6d6}'..='\u{6dc}'
            | '\u{6df}'..='\u{6e4}'
            | '\u{6e7}'
            | '\u{6e8}'
            | '\u{6ea}'..='\u{6ed}'
    )
}

#[cfg(test)]
mod tests {
    use super::{Sought, folded};

    #[test]
    fn case_and_accents_do_not_matter_in_any_language() {
        for (name, typed) in [
            ("Zażółć Gęślą JAŹŃ.txt", "zazolc gesla jazn"),
            ("Straße in München", "strasse munchen"),
            ("STRASSE", "straße"),
            ("Résumé naïve café", "resume naive cafe"),
            ("resume", "Résumé"),
            ("Ἀθήνα ΟΔΟΣ", "αθηνα οδος"),
            ("Ёлка", "елка"),
            ("İstanbul", "istanbul"),
            ("أَحْمَدُ مُصْطَفَى", "احمد مصطفي"),
            ("مـــرحبا", "مرحبا"),
            ("Ｆｕｌｌ ﬁle", "full file"),
            ("Søren Łukasz Đorđe", "soren lukasz dorde"),
            ("Việt Nam", "viet nam"),
        ] {
            assert!(Sought::of(typed).is_in(name), "{typed} in {name}");
        }
    }

    #[test]
    fn letters_and_vowels_that_are_no_accents_are_kept_apart() {
        assert!(!Sought::of("мои").is_in("мой"));
        assert!(!Sought::of("が").is_in("か"));
        assert!(Sought::of("क").is_in("की"));
        assert!(!Sought::of("कि").is_in("की"));
        assert_eq!(folded("Й"), folded("й"));
        assert_ne!(folded("й"), folded("и"));
    }

    #[test]
    fn words_are_found_in_any_order_and_all_of_them() {
        let sought = Sought::of("  2024   Invoice ");

        assert!(sought.is_in("invoice-acme-2024.pdf"));
        assert!(!sought.is_in("invoice-acme-2023.pdf"));
        assert_eq!(sought.missing_in("invoice.pdf"), ["2024"]);
        assert!(Sought::of("   ").is_empty());
        assert!(Sought::of("").is_in("anything"));
    }
}
