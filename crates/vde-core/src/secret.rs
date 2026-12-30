use std::{fmt, ops::Range};

use zeroize::{Zeroize, Zeroizing};

const INITIAL: usize = 64;

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(typed: String) -> Self {
        Self(Zeroizing::new(typed))
    }

    pub fn of(typed: &str) -> Self {
        let mut secret = Self::with_capacity(typed.len().max(INITIAL));

        secret.0.push_str(typed);
        secret
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self(Zeroizing::new(String::with_capacity(capacity)))
    }

    pub fn reveal(&self) -> &str {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn clear(&mut self) {
        self.0.zeroize();
    }

    pub fn push(&mut self, letter: char) {
        self.grow_to(self.0.len() + letter.len_utf8());
        self.0.push(letter);
    }

    pub fn push_str(&mut self, text: &str) {
        self.grow_to(self.0.len() + text.len());
        self.0.push_str(text);
    }

    pub fn insert_str(&mut self, at: usize, text: &str) {
        self.grow_to(self.0.len() + text.len());
        self.0.insert_str(at, text);
    }

    pub fn remove_range(&mut self, range: Range<usize>) {
        self.0.replace_range(range, "");
    }

    pub fn replace_with(&mut self, text: &str) {
        self.0.zeroize();
        self.grow_to(text.len());
        self.0.push_str(text);
    }

    fn grow_to(&mut self, needed: usize) {
        if needed <= self.0.capacity() {
            return;
        }

        let next = needed.max(self.0.capacity().saturating_mul(2)).max(INITIAL);
        let mut grown = Zeroizing::new(String::with_capacity(next));

        grown.push_str(&self.0);

        let old = std::mem::replace(&mut self.0, grown);

        drop(old);
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret")
    }
}

#[cfg(test)]
mod tests {
    use super::Secret;

    #[test]
    fn debug_of_a_secret_says_nothing_of_it_not_even_its_length() {
        let short = Secret::of("a");
        let long = Secret::of("hunter2-very-long-password");

        assert_eq!(format!("{short:?}"), "Secret");
        assert_eq!(format!("{long:?}"), "Secret");
        assert!(!format!("{long:?}").contains("hunter2"));
    }

    #[test]
    fn growing_a_secret_while_typing_keeps_the_text_right() {
        let mut secret = Secret::default();
        let long = "a".repeat(200);

        for letter in long.chars() {
            secret.push(letter);
        }

        assert_eq!(secret.reveal(), long);

        secret.insert_str(100, "middle-ö-");

        assert_eq!(secret.len(), 200 + "middle-ö-".len());
        assert!(secret.reveal().contains("middle-ö-"));

        secret.remove_range(100..100 + "middle-ö-".len());

        assert_eq!(secret.reveal(), long);

        secret.clear();

        assert!(secret.is_empty());
        assert_eq!(secret.reveal(), "");
    }

    #[test]
    fn replacing_and_cloning_keep_their_own_text() {
        let mut first = Secret::of("one");

        let second = first.clone();

        first.replace_with("two");

        assert_eq!(first.reveal(), "two");
        assert_eq!(second.reveal(), "one");
    }
}
