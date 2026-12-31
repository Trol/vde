use std::{
    collections::HashSet,
    hint::black_box,
    sync::LazyLock,
    time::{Duration, Instant},
};

use vde_words::Language;

use crate::{
    Book, Group, Set, Takes, Tone, Tones,
    book::{items, told_in},
};

static ENGLISH: LazyLock<Book> = LazyLock::new(|| Book::in_language(Language::English));
static GERMAN: LazyLock<Book> = LazyLock::new(|| Book::in_language(Language::German));
static POLISH: LazyLock<Book> = LazyLock::new(|| Book::in_language(Language::Polish));
static ARABIC: LazyLock<Book> = LazyLock::new(|| Book::in_language(Language::Arabic));

fn first<'a>(book: &'a Book, sought: &str, count: usize) -> Vec<&'a str> {
    book.find(sought)
        .iter()
        .take(count)
        .map(|item| item.text())
        .collect()
}

#[test]
fn every_fully_qualified_emoji_of_unicode_18_is_there() {
    const FULLY_QUALIFIED: usize = 3963;

    let emoji: Vec<_> = ENGLISH
        .items()
        .iter()
        .filter(|item| item.group().set() == Set::Emoji)
        .collect();
    let worn: usize = emoji
        .iter()
        .map(|item| match item.takes() {
            Takes::Nothing => 0,
            Takes::One => Tone::ALL.len(),
            Takes::Two => Tone::ALL.len() * Tone::ALL.len(),
        })
        .sum();

    assert_eq!(emoji.len() + worn, FULLY_QUALIFIED);
}

#[test]
fn every_item_has_a_name_in_every_language() {
    let listed = items();

    for language in Language::ALL {
        let (headings, names, words) = told_in(language);

        assert_eq!(names.len(), listed.len(), "{language:?}");
        assert_eq!(words.len(), listed.len(), "{language:?}");
        assert_eq!(headings.len(), Group::ALL.len(), "{language:?}");

        let named_in_english: Vec<&str> = listed
            .iter()
            .zip(&names)
            .filter(|(_, name)| name.is_empty())
            .map(|(item, _)| item.text())
            .collect();

        assert_eq!(named_in_english, Vec::<&str>::new(), "{language:?}");
    }
}

#[test]
fn the_items_come_group_after_group_and_none_twice() {
    let mut groups: Vec<Group> = ENGLISH.items().iter().map(|item| item.group()).collect();

    groups.dedup();

    assert_eq!(groups, Group::ALL);

    let texts: HashSet<&str> = ENGLISH.items().iter().map(|item| item.text()).collect();

    assert_eq!(texts.len(), ENGLISH.items().len());
    assert_eq!(ENGLISH.group(Group::Smileys).next().unwrap().text(), "😀");
    assert_eq!(GERMAN.group_name(Group::Money), "Währungen");
    assert_eq!(POLISH.group_name(Group::Arrows), "Strzałki");
}

#[test]
fn a_name_that_begins_so_comes_before_a_word_of_a_name_and_that_before_a_search_word() {
    assert_eq!(first(&ENGLISH, "cat", 5), ["🐈", "😹", "😼", "🐱", "😺"]);
    assert_eq!(first(&GERMAN, "sonne", 3), ["☀️", "🌞", "⛅"]);
    assert_eq!(first(&POLISH, "słońce", 3), ["☀️", "🌞", "⛅"]);
    assert_eq!(first(&ARABIC, "شمس", 3), ["☀️", "😎", "🌞"]);

    let found = ENGLISH.find("sun");
    let place = |text| found.iter().position(|item| item.text() == text).unwrap();

    assert!(place("☀️") < place("🌻"));
    assert!(place("🌻") < place("😎"));
}

#[test]
fn several_words_all_have_to_match() {
    assert_eq!(first(&ENGLISH, "red heart", 9), ["❤️", "🫀"]);
    assert_eq!(first(&ENGLISH, "heart red", 9), ["❤️", "🫀"]);
    assert_eq!(first(&ENGLISH, "red heart zebra", 9), Vec::<&str>::new());
}

#[test]
fn german_umlauts_and_sharp_s_may_be_typed_without_them() {
    assert_eq!(first(&GERMAN, "grün apfel", 9), ["🍏"]);
    assert_eq!(first(&GERMAN, "GRUN APFEL", 9), ["🍏"]);
    assert_eq!(first(&GERMAN, "fuß", 2), ["🦶", "🚶"]);
    assert_eq!(GERMAN.find("fuß").len(), GERMAN.find("fuss").len());
    assert_eq!(first(&GERMAN, "schildkrote", 9), ["🐢"]);
}

#[test]
fn polish_letters_may_be_typed_plain() {
    assert_eq!(first(&POLISH, "żółw", 1), ["🐢"]);
    assert_eq!(first(&POLISH, "zolw", 1), ["🐢"]);
    assert_eq!(first(&POLISH, "łza", 9), first(&POLISH, "lza", 9));
    assert_eq!(first(&POLISH, "lza", 1), ["🥲"]);
}

#[test]
fn arabic_is_found_with_and_without_its_vowel_marks_and_its_article() {
    let plain = first(&ARABIC, "قلب احمر", 3);

    assert_eq!(plain, ["❤️", "♥️", "♥"]);
    assert_eq!(first(&ARABIC, "قَلْب أَحْمَر", 3), plain);
    assert_eq!(first(&ARABIC, "القلب الأحمر", 3), plain);
    assert_eq!(first(&ARABIC, "ألمانيا", 1), ["🇩🇪"]);
    assert_eq!(first(&ARABIC, "إمارات", 1), ["🇦🇪"]);
}

#[test]
fn english_is_found_too_after_what_the_language_has() {
    assert_eq!(first(&GERMAN, "thumbs", 9), ["👍", "👎"]);
    assert_eq!(first(&POLISH, "thumbs", 9), ["👍", "👎"]);
    assert_eq!(first(&ARABIC, "thumbs", 9), ["👍", "👎"]);
    assert_eq!(first(&GERMAN, "herz", 1), ["♥️"]);

    let cats = first(&GERMAN, "cat", 4);

    assert_eq!(cats, ["🤼", "🤼‍♂️", "🤼‍♀️", "🐈"]);
}

#[test]
fn flags_are_found_by_their_country() {
    for (book, sought, flag) in [
        (&ENGLISH, "flag germany", "🇩🇪"),
        (&GERMAN, "flagge deutschland", "🇩🇪"),
        (&POLISH, "flaga polska", "🇵🇱"),
        (&ARABIC, "علم مصر", "🇪🇬"),
    ] {
        assert_eq!(first(book, sought, 9), [flag], "{sought}");
    }
}

#[test]
fn symbols_are_found_by_name_and_by_themselves() {
    assert_eq!(first(&ENGLISH, "degree", 1), ["°"]);
    assert_eq!(first(&POLISH, "stopień", 1), ["°"]);
    assert_eq!(first(&ARABIC, "درجة", 1), ["°"]);
    assert_eq!(first(&GERMAN, "halbgeviert", 1), ["–"]);
    assert_eq!(first(&ENGLISH, "euro", 2), ["€", "💶"]);
    assert_eq!(first(&ENGLISH, "→", 9), ["→"]);
    assert_eq!(first(&ENGLISH, " ° ", 9), ["°"]);
}

#[test]
fn nothing_is_found_for_nothing() {
    for sought in ["", "   ", "qqqq", "::"] {
        assert!(ENGLISH.find(sought).is_empty(), "{sought:?}");
    }
}

#[test]
fn a_single_letter_finds_its_special_letters_first() {
    assert_eq!(first(&ENGLISH, "a", 7), ["à", "á", "â", "ä", "ã", "å", "ā"]);
    assert_eq!(first(&GERMAN, "A", 4), ["à", "á", "â", "ä"]);
    assert_eq!(first(&POLISH, "l", 5), ["ĺ", "ļ", "ľ", "ŀ", "ł"]);
    assert_eq!(first(&POLISH, "ł", 2), ["ł", "ĺ"]);
    assert_eq!(first(&ARABIC, "s", 2), ["ß", "ś"]);
    assert_eq!(first(&GERMAN, "ä", 1), ["ä"]);

    let of_a: Vec<&str> = ENGLISH.letters('A').map(|item| item.text()).collect();

    assert_eq!(of_a, ["à", "á", "â", "ä", "ã", "å", "ā", "ă", "ą", "æ"]);
}

#[test]
fn letters_have_names_and_capitals() {
    let named = |book: &Book, text| book.known(text).unwrap().item.name();

    assert_eq!(named(&ENGLISH, "ą"), "a with ogonek");
    assert_eq!(named(&GERMAN, "ü"), "u mit Umlaut");
    assert_eq!(named(&POLISH, "ć"), "c z kreską");
    assert_eq!(named(&ARABIC, "é"), "حرف e مع نبرة حادة");

    for (lower, capital) in [("ą", Some("Ą")), ("ß", Some("ẞ")), ("ı", None), ("İ", None)] {
        assert_eq!(ENGLISH.known(lower).unwrap().item.capital(), capital);
    }

    let known = ENGLISH.known("Ł").unwrap();

    assert!(known.is_capital);
    assert_eq!(known.item.text(), "ł");
}

#[test]
fn a_tone_goes_onto_one_person() {
    let waving = ENGLISH.known("👋").unwrap().item;
    let pointing = ENGLISH.known("☝️").unwrap().item;
    let healer = ENGLISH.known("🧑‍⚕️").unwrap().item;

    assert_eq!(waving.takes(), Takes::One);
    assert_eq!(waving.toned(Some(Tones::Both(Tone::Dark))), "👋🏿");
    assert_eq!(
        waving.toned(Some(Tones::Each(Tone::Light, Tone::Dark))),
        "👋🏻"
    );
    assert_eq!(waving.toned(None), "👋");
    assert_eq!(pointing.toned(Some(Tones::Both(Tone::Medium))), "☝🏽");
    assert_eq!(healer.toned(Some(Tones::Both(Tone::Light))), "🧑🏻‍⚕️");

    let cat = ENGLISH.known("🐈").unwrap().item;

    assert_eq!(cat.takes(), Takes::Nothing);
    assert_eq!(cat.toned(Some(Tones::Both(Tone::Dark))), "🐈");
}

#[test]
fn two_people_wear_one_tone_or_one_each() {
    let tones = Tones::Each(Tone::Light, Tone::Dark);

    for (plain, both, each) in [
        ("🤝", "🤝🏻", "🫱🏻‍🫲🏿"),
        ("👫", "👫🏻", "👩🏻‍🤝‍👨🏿"),
        ("🧑‍🤝‍🧑", "🧑🏻‍🤝‍🧑🏻", "🧑🏻‍🤝‍🧑🏿"),
        ("💏", "💏🏻", "🧑🏻‍❤️‍💋‍🧑🏿"),
    ] {
        let item = ENGLISH.known(plain).unwrap().item;

        assert_eq!(item.takes(), Takes::Two, "{plain}");
        assert_eq!(item.toned(Some(Tones::Both(Tone::Light))), both);
        assert_eq!(item.toned(Some(tones)), each);
    }
}

#[test]
fn every_tone_that_is_put_on_comes_off_again() {
    let mut seen = HashSet::new();

    for item in ENGLISH.items() {
        for first in Tone::ALL {
            for second in Tone::ALL {
                let tones = Tones::of(first, second);
                let fits = match item.takes() {
                    Takes::Nothing => false,
                    Takes::One => first == second,
                    Takes::Two => true,
                };

                if !fits {
                    continue;
                }

                let worn = item.toned(Some(tones)).into_owned();
                let known = ENGLISH.known(&worn).unwrap();

                assert_eq!(known.item.text(), item.text(), "{worn}");
                assert_eq!(known.tones, Some(tones), "{worn}");
                assert!(seen.insert(worn));
            }
        }
    }

    assert!(ENGLISH.known("🐈🏿").is_none());
}

#[test]
#[ignore = "measures: run with --release and --nocapture"]
fn how_long_loading_and_searching_take() {
    const ROUNDS: u32 = 200;
    const SOUGHT: [&str; 8] = ["a", "s", "sun", "heart", "red heart", "flag", "qqqq", "قلب"];

    for language in Language::ALL {
        let begun = Instant::now();
        let book = Book::in_language(language);

        println!("{}: loaded in {:?}", language.code(), begun.elapsed());

        for sought in SOUGHT {
            let begun = Instant::now();

            for _ in 0..ROUNDS {
                black_box(book.find(black_box(sought)));
            }

            let took = begun.elapsed() / ROUNDS;

            println!(
                "  {sought:?}: {} found in {took:?}",
                book.find(sought).len()
            );

            if !cfg!(debug_assertions) {
                assert!(took < Duration::from_millis(1), "{language:?} {sought:?}");
            }
        }
    }
}

#[test]
fn what_is_toned_is_found_as_the_emoji_itself() {
    assert_eq!(first(&ENGLISH, "👋🏿", 9), ["👋"]);
    assert_eq!(first(&ENGLISH, "Ą", 1), ["ą"]);
}

#[test]
fn of_what_is_found_as_well_that_which_is_used_often_comes_first() {
    let book = Book::in_language(Language::English);

    for (sought, first) in [("heart", "❤️"), ("fire", "🔥"), ("tears", "😂")] {
        assert_eq!(book.find(sought)[0].text(), first, "{sought}");
    }
}
