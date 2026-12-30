use std::env;

use parking_lot::RwLock;

use crate::{Language, Numbers, language::code_in};

#[derive(Clone, Copy, Debug)]
struct Voice {
    spoken: Language,
    chosen: Option<Language>,
    numbers: Numbers,
}

static VOICE: RwLock<Voice> = RwLock::new(Voice {
    spoken: Language::English,
    chosen: None,
    numbers: Numbers::BRITISH,
});

pub fn spoken() -> Language {
    VOICE.read().spoken
}

pub fn chosen() -> Option<Language> {
    VOICE.read().chosen
}

pub fn numbers() -> Numbers {
    VOICE.read().numbers
}

pub fn settle(chosen: Option<Language>) {
    let languages = env::var("LANGUAGE").ok();
    let spoken = chosen.unwrap_or_else(|| {
        Language::wished_by(languages.as_deref(), &locale_said_for("LC_MESSAGES"))
    });

    let numbers = Numbers::named(&locale_of(chosen, locale_said_for("LC_NUMERIC")));

    *VOICE.write() = Voice {
        spoken,
        chosen,
        numbers,
    };
}

pub fn locale_for(category: &str) -> String {
    locale_of(chosen(), locale_said_for(category))
}

fn locale_said_for(category: &str) -> String {
    ["LC_ALL", category, "LANG"]
        .into_iter()
        .filter_map(|name| env::var(name).ok())
        .find(|said| !said.is_empty())
        .unwrap_or_default()
}

fn locale_of(chosen: Option<Language>, said: String) -> String {
    match chosen {
        Some(language) if code_in(&said) != language.code() => language.locale().to_owned(),
        _ => said,
    }
}

#[cfg(test)]
mod tests {
    use super::{chosen, locale_of, numbers, settle, spoken};
    use crate::{Language, common};

    #[test]
    fn a_region_of_the_chosen_language_is_kept_and_another_is_not() {
        let said = || "de_AT.UTF-8".to_owned();

        assert_eq!(locale_of(None, said()), "de_AT.UTF-8");
        assert_eq!(locale_of(Some(Language::German), said()), "de_AT.UTF-8");
        assert_eq!(locale_of(Some(Language::Polish), said()), "pl_PL");
    }

    #[test]
    fn what_is_chosen_is_spoken_from_then_on() {
        assert_eq!(spoken(), Language::English);
        assert_eq!(common::not_now(), "Not now");

        settle(Some(Language::German));

        assert_eq!(chosen(), Some(Language::German));
        assert_eq!(common::not_now(), "Nicht jetzt");
        assert_eq!(numbers().decimal(1.5, 1), "1,5");
    }

    #[test]
    fn a_count_is_told_in_the_form_of_the_language() {
        settle(Some(Language::Polish));

        for (count, told) in [(1, "1 element"), (3, "3 elementy"), (12, "12 elementów")] {
            assert_eq!(common::items(count), told);
        }
    }
}
