use vde_core::Secret;
use yescrypt::{PasswordHasher, Yescrypt, password_hash};

use crate::words;

#[derive(Debug, thiserror::Error)]
pub enum Unhashed {
    #[error("{}", words::password_no_salt(source))]
    NoSalt {
        #[source]
        source: getrandom::Error,
    },
    #[error("{}", words::password_not_hashed(source))]
    NotHashed {
        #[source]
        source: password_hash::Error,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Strength {
    VeryWeak,
    Weak,
    Good,
    Strong,
}

impl Strength {
    pub fn told(self) -> &'static str {
        match self {
            Self::VeryWeak => words::strength_very_weak(),
            Self::Weak => words::strength_weak(),
            Self::Good => words::strength_good(),
            Self::Strong => words::strength_strong(),
        }
    }
}

pub fn hashed(password: &Secret) -> Result<Secret, Unhashed> {
    const SALT: usize = 16;

    let mut salt = [0; SALT];

    getrandom::fill(&mut salt).map_err(|source| Unhashed::NoSalt { source })?;

    Yescrypt::default()
        .hash_password_with_salt(password.reveal().as_bytes(), &salt)
        .map(|hash| Secret::of(hash.as_str()))
        .map_err(|source| Unhashed::NotHashed { source })
}

pub fn judged(password: &str, names: &[&str]) -> Strength {
    const WEAK_FROM: f64 = 28.0;
    const GOOD_FROM: f64 = 45.0;
    const STRONG_FROM: f64 = 70.0;

    let small = password.to_lowercase();

    if is_guessed_first(&small) {
        return Strength::VeryWeak;
    }

    let bits = counted(&small, names) as f64 * f64::from(pool(password)).log2();

    match bits {
        bits if bits < WEAK_FROM => Strength::VeryWeak,
        bits if bits < GOOD_FROM => Strength::Weak,
        bits if bits < STRONG_FROM => Strength::Good,
        _ => Strength::Strong,
    }
}

fn is_guessed_first(small: &str) -> bool {
    const COMMON: [&str; 24] = [
        "password",
        "passw0rd",
        "p@ssword",
        "p@ssw0rd",
        "qwerty",
        "qwertyuiop",
        "qwertz",
        "azerty",
        "asdfghjkl",
        "letmein",
        "welcome",
        "admin",
        "login",
        "iloveyou",
        "monkey",
        "dragon",
        "sunshine",
        "princess",
        "football",
        "secret",
        "changeme",
        "hasło",
        "passwort",
        "abc123",
    ];

    let bare = small.trim_end_matches(|letter: char| !letter.is_alphabetic());

    COMMON
        .iter()
        .any(|common| *common == small || *common == bare)
}

fn counted(small: &str, names: &[&str]) -> usize {
    const SHORTEST_NAME: usize = 3;

    let unnamed = names
        .iter()
        .flat_map(|name| name.split_whitespace())
        .map(str::to_lowercase)
        .filter(|name| name.chars().count() >= SHORTEST_NAME)
        .fold(small.to_owned(), |left, name| left.replace(&name, ""));
    let mut before = None;
    let mut letters = Vec::new();
    let mut length: usize = 0;

    for letter in unnamed.chars() {
        let runs_on =
            before.is_some_and(|before: char| u32::from(before).abs_diff(u32::from(letter)) <= 1);

        if !runs_on {
            length += 1;
        }

        if !letters.contains(&letter) {
            letters.push(letter);
        }

        before = Some(letter);
    }

    length.min(letters.len() * 2)
}

fn pool(password: &str) -> u32 {
    let has = |is: fn(&char) -> bool| password.chars().any(|letter| is(&letter));
    let pools = [
        (has(char::is_ascii_lowercase), 26),
        (has(char::is_ascii_uppercase), 26),
        (has(char::is_ascii_digit), 10),
        (
            has(|letter| letter.is_ascii() && !letter.is_ascii_alphanumeric()),
            33,
        ),
        (has(|letter| !letter.is_ascii()), 50),
    ];

    pools
        .into_iter()
        .filter_map(|(is_used, size)| is_used.then_some(size))
        .sum::<u32>()
        .max(1)
}

#[cfg(test)]
mod tests {
    use vde_core::Secret;
    use yescrypt::{PasswordVerifier, Yescrypt};

    use super::{Strength, hashed, judged};

    #[test]
    fn a_password_is_judged_by_how_long_it_would_take_to_guess() {
        let names = ["Some One", "someone"];

        for (password, strength) in [
            ("", Strength::VeryWeak),
            ("abc", Strength::VeryWeak),
            ("123456789012", Strength::VeryWeak),
            ("aaaaaaaaaaaaaaaa", Strength::VeryWeak),
            ("Password123!", Strength::VeryWeak),
            ("someone2024", Strength::VeryWeak),
            ("kwiatek12", Strength::Weak),
            ("kwiatek w oknie", Strength::Strong),
            ("Gr7#mq2", Strength::Good),
            ("Vanilla-Harbour-28-lantern", Strength::Strong),
        ] {
            assert_eq!(judged(password, &names), strength, "{password}");
        }
    }

    #[test]
    fn the_hash_is_that_of_the_library_the_system_checks_passwords_with() {
        const OF_LIBXCRYPT: &str =
            "$y$j9T$WZaPV7LSUEKMo34.$TlhXgWiXni14/WXvzUCSfvioNRifAo0dkceowRrWHt5";

        assert!(
            Yescrypt::default()
                .verify_password(b"it's me", OF_LIBXCRYPT)
                .is_ok()
        );
    }

    #[test]
    fn what_is_hashed_is_what_the_system_can_check_and_never_the_same_twice() {
        let password = Secret::of("it's me");
        let (first, second) = (hashed(&password).unwrap(), hashed(&password).unwrap());

        assert!(first.reveal().starts_with("$y$j9T$"), "{}", first.reveal());
        assert_ne!(first, second);
        assert!(
            Yescrypt::default()
                .verify_password(b"it's me", first.reveal())
                .is_ok()
        );
        assert!(
            Yescrypt::default()
                .verify_password(b"it's not", first.reveal())
                .is_err()
        );
    }
}
