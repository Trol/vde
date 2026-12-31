use std::borrow::Cow;

use vde_words::Language;

use crate::{
    often::place_among_the_often_used,
    search::{Index, Sought, as_often_used},
    tones::{Takes, Tones, filled, read_from},
};

const HEADING: char = '\t';

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Group {
    Smileys,
    People,
    Animals,
    Food,
    Travel,
    Activities,
    Objects,
    Symbols,
    Flags,
    Arrows,
    Maths,
    Money,
    Punctuation,
    Marks,
    Letters,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    Emoji,
    Symbols,
    Letters,
}

#[derive(Clone, Debug)]
pub struct Item {
    text: &'static str,
    name: &'static str,
    group: Group,
    base: Option<char>,
    capital: Option<&'static str>,
    one_tone: Option<&'static str>,
    two_tones: Option<&'static str>,
}

#[derive(Clone, Copy, Debug)]
pub struct Known<'a> {
    pub item: &'a Item,
    pub tones: Option<Tones>,
    pub is_capital: bool,
}

pub struct Book {
    language: Language,
    items: Vec<Item>,
    headings: Vec<(Group, &'static str)>,
    own: Index,
    english: Option<Index>,
}

impl Group {
    pub const ALL: [Self; 15] = [
        Self::Smileys,
        Self::People,
        Self::Animals,
        Self::Food,
        Self::Travel,
        Self::Activities,
        Self::Objects,
        Self::Symbols,
        Self::Flags,
        Self::Arrows,
        Self::Maths,
        Self::Money,
        Self::Punctuation,
        Self::Marks,
        Self::Letters,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            Self::Smileys => "smileys",
            Self::People => "people",
            Self::Animals => "animals",
            Self::Food => "food",
            Self::Travel => "travel",
            Self::Activities => "activities",
            Self::Objects => "objects",
            Self::Symbols => "symbols",
            Self::Flags => "flags",
            Self::Arrows => "arrows",
            Self::Maths => "maths",
            Self::Money => "money",
            Self::Punctuation => "punctuation",
            Self::Marks => "marks",
            Self::Letters => "letters",
        }
    }

    pub fn coded(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|group| group.code() == code)
    }

    pub const fn set(self) -> Set {
        match self {
            Self::Smileys
            | Self::People
            | Self::Animals
            | Self::Food
            | Self::Travel
            | Self::Activities
            | Self::Objects
            | Self::Symbols
            | Self::Flags => Set::Emoji,

            Self::Arrows | Self::Maths | Self::Money | Self::Punctuation | Self::Marks => {
                Set::Symbols
            }

            Self::Letters => Set::Letters,
        }
    }
}

impl Item {
    pub const fn text(&self) -> &'static str {
        self.text
    }

    pub const fn name(&self) -> &'static str {
        self.name
    }

    pub const fn group(&self) -> Group {
        self.group
    }

    pub const fn base(&self) -> Option<char> {
        self.base
    }

    pub const fn capital(&self) -> Option<&'static str> {
        self.capital
    }

    pub const fn takes(&self) -> Takes {
        match (self.one_tone, self.two_tones) {
            (None, _) => Takes::Nothing,
            (Some(_), None) => Takes::One,
            (Some(_), Some(_)) => Takes::Two,
        }
    }

    pub fn toned(&self, tones: Option<Tones>) -> Cow<'static, str> {
        let pattern = match tones {
            Some(Tones::Each(..)) => self.two_tones.or(self.one_tone),
            Some(Tones::Both(_)) => self.one_tone,
            None => None,
        };

        pattern
            .zip(tones)
            .map_or(Cow::Borrowed(self.text), |(pattern, tones)| {
                Cow::Owned(filled(pattern, tones))
            })
    }

    fn tones_of(&self, text: &str) -> Option<Tones> {
        [self.one_tone, self.two_tones]
            .into_iter()
            .flatten()
            .find_map(|pattern| read_from(pattern, text))
    }
}

impl Book {
    pub fn in_language(language: Language) -> Self {
        let mut items = items();
        let (headings, names, words) = told_in(language);
        let english = (language != Language::English).then(|| told_in(Language::English));

        let own = Index::of(&names, &words);

        for (place, item) in items.iter_mut().enumerate() {
            item.name = names.get(place).copied().unwrap_or_default();

            if item.name.is_empty() {
                item.name = english
                    .as_ref()
                    .and_then(|(_, names, _)| names.get(place).copied())
                    .unwrap_or_default();
            }
        }

        Self {
            language,
            items,
            headings,
            own,
            english: english.map(|(_, names, words)| Index::of(&names, &words)),
        }
    }

    pub const fn language(&self) -> Language {
        self.language
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn group(&self, group: Group) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(move |item| item.group == group)
    }

    pub fn group_name(&self, group: Group) -> &'static str {
        self.headings
            .iter()
            .find(|(headed, _)| *headed == group)
            .map_or("", |(_, name)| name)
    }

    pub fn letters(&self, base: char) -> impl Iterator<Item = &Item> {
        let base = base.to_lowercase().next();

        self.items
            .iter()
            .filter(move |item| item.base.is_some() && item.base == base)
    }

    pub fn known(&self, text: &str) -> Option<Known<'_>> {
        let plain = |item| Known {
            item,
            tones: None,
            is_capital: false,
        };

        if let Some(item) = self.items.iter().find(|item| item.text == text) {
            return Some(plain(item));
        }

        if let Some(item) = self.items.iter().find(|item| item.capital == Some(text)) {
            return Some(Known {
                is_capital: true,
                ..plain(item)
            });
        }

        self.items.iter().find_map(|item| {
            item.tones_of(text).map(|tones| Known {
                tones: Some(tones),
                ..plain(item)
            })
        })
    }

    pub fn find(&self, sought: &str) -> Vec<&Item> {
        const AS_TYPED: u32 = 0;
        const BY_ITS_BASE: u32 = 1;
        const BY_WORDS: u32 = 2;
        const IN_ENGLISH: u32 = 16;

        let typed = sought.trim();

        if typed.is_empty() {
            return Vec::new();
        }

        let exact = self.known(typed).map(|known| known.item);
        let sought = Sought::of(typed);
        let letter = sought.single_letter();

        let mut found: Vec<(u32, usize, usize)> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(place, item)| {
                let rank = if exact.is_some_and(|exact| std::ptr::eq(exact, item)) {
                    AS_TYPED
                } else if letter.is_some() && item.base == letter {
                    BY_ITS_BASE
                } else if let Some(rank) = self.own.rank(place, &sought) {
                    if let Some(often) = place_among_the_often_used(item.text) {
                        return Some((BY_WORDS + as_often_used(rank), often, place));
                    }

                    BY_WORDS + rank
                } else {
                    BY_WORDS + IN_ENGLISH + self.english.as_ref()?.rank(place, &sought)?
                };

                Some((rank, usize::MAX, place))
            })
            .collect();

        found.sort_unstable();
        found
            .into_iter()
            .map(|(.., place)| &self.items[place])
            .collect()
    }
}

pub(crate) fn items() -> Vec<Item> {
    const ITEMS: &str = include_str!("../assets/unicode/items.txt");

    let mut items = Vec::with_capacity(ITEMS.len() / 8);
    let mut group = Group::Smileys;
    let mut base = None;

    for line in ITEMS.lines() {
        let mut parts = line.strip_prefix(HEADING).unwrap_or(line).split('\t');

        let first = parts.next().unwrap_or_default();

        if line.starts_with(HEADING) {
            group = Group::coded(first).unwrap_or(group);
            base = parts.next().and_then(|base| base.chars().next());
            continue;
        }

        let mut part = || parts.next().filter(|part| !part.is_empty());

        let (second, third) = (part(), part());
        let is_a_letter = group == Group::Letters;

        items.push(Item {
            text: first,
            name: "",
            group,
            base,
            capital: second.filter(|_| is_a_letter),
            one_tone: second.filter(|_| !is_a_letter),
            two_tones: third,
        });
    }

    items
}

pub(crate) type Told = (
    Vec<(Group, &'static str)>,
    Vec<&'static str>,
    Vec<&'static str>,
);

pub(crate) fn told_in(language: Language) -> Told {
    let told = match language {
        Language::English => include_str!("../assets/unicode/en.txt"),
        Language::German => include_str!("../assets/unicode/de.txt"),
        Language::Polish => include_str!("../assets/unicode/pl.txt"),
        Language::Arabic => include_str!("../assets/unicode/ar.txt"),
    };
    let mut headings = Vec::new();
    let mut names = Vec::new();
    let mut words = Vec::new();

    for line in told.lines() {
        if let Some(heading) = line.strip_prefix(HEADING) {
            let named = heading
                .split_once('\t')
                .and_then(|(code, name)| Some((Group::coded(code)?, name)));

            headings.extend(named);
            continue;
        }

        let (name, said) = line.split_once('\t').unwrap_or((line, ""));

        names.push(name);
        words.push(said);
    }

    (headings, names, words)
}
