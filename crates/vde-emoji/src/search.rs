use std::ops::Range;

use crate::fold::{folded, is_of_a_word, words_of};

const ARTICLE: &str = "ال";

const THE_NAME: u32 = 0;
const BEGINS_THE_NAME: u32 = 1;
const IN_THE_NAME: u32 = 3;
const IN_THE_WORDS: u32 = 5;

struct Entry {
    name: String,
    words: &'static str,
    initials: u64,
}

pub(crate) struct Index {
    entries: Vec<Entry>,
}

pub(crate) struct Sought {
    whole: String,
    words: Vec<String>,
    initials: u64,
    letter: Option<char>,
}

impl Sought {
    pub(crate) fn of(typed: &str) -> Self {
        let folded = folded(typed);
        let words: Vec<String> = words_of(&folded).map(str::to_owned).collect();
        let mut letters = typed.chars();

        let letter = letters
            .next()
            .filter(|_| letters.next().is_none())
            .and_then(|_| {
                let mut plain = folded.chars();

                plain.next().filter(|_| plain.next().is_none())
            });

        Self {
            whole: words.join(" "),
            initials: words
                .iter()
                .filter_map(|word| without_article(word).chars().next())
                .fold(0, |all, letter| all | bit_of(letter)),
            words,
            letter,
        }
    }

    pub(crate) const fn single_letter(&self) -> Option<char> {
        self.letter
    }
}

impl Index {
    pub(crate) fn of(names: &[&'static str], words: &[&'static str]) -> Self {
        let entries = names
            .iter()
            .zip(words)
            .map(|(name, words)| {
                let folded = folded(name);
                let mut joined = String::with_capacity(folded.len());

                for word in words_of(&folded) {
                    if !joined.is_empty() {
                        joined.push(' ');
                    }

                    joined.push_str(word);
                }

                let initials = joined
                    .split(' ')
                    .chain(words.split(' '))
                    .flat_map(|word| [Some(word), word.strip_prefix(ARTICLE)])
                    .filter_map(|word| word?.chars().next())
                    .fold(0, |all, letter| all | bit_of(letter));

                Entry {
                    name: joined,
                    words,
                    initials,
                }
            })
            .collect();

        Self { entries }
    }

    pub(crate) fn rank(&self, place: usize, sought: &Sought) -> Option<u32> {
        let entry = self.entries.get(place)?;

        if sought.words.is_empty() || entry.initials & sought.initials != sought.initials {
            return None;
        }

        let mut is_of_the_name = true;
        let mut is_whole = true;

        for word in &sought.words {
            let in_name = best_of(&entry.name, word);
            let best = in_name.or_else(|| {
                is_of_the_name = false;
                best_of(entry.words, word)
            })?;

            is_whole &= best;
        }

        if entry.name == sought.whole {
            return Some(THE_NAME);
        }

        let begins = entry.name.starts_with(&sought.whole)
            || without_article(&entry.name).starts_with(without_article(&sought.whole));
        let tier = if begins {
            BEGINS_THE_NAME
        } else if is_of_the_name {
            IN_THE_NAME
        } else {
            IN_THE_WORDS
        };

        Some(tier + u32::from(!is_whole))
    }
}

pub(crate) const fn as_often_used(rank: u32) -> u32 {
    if rank == IN_THE_NAME {
        BEGINS_THE_NAME
    } else {
        rank
    }
}

pub fn marked(name: &str, sought: &str) -> Vec<Range<usize>> {
    let sought = Sought::of(sought);
    let mut found = Vec::new();

    for word in name.split(|letter: char| !is_part_of_a_written_word(letter)) {
        let plain = folded(word);
        let bare = without_article(&plain);

        let matched = sought
            .words
            .iter()
            .filter_map(|typed| {
                if plain.starts_with(typed.as_str()) {
                    Some(typed.len())
                } else if bare.starts_with(without_article(typed)) {
                    Some(plain.len() - bare.len() + without_article(typed).len())
                } else {
                    None
                }
            })
            .max();
        let Some(length) = matched else {
            continue;
        };
        let start = word.as_ptr() as usize - name.as_ptr() as usize;
        let mut covered = 0;
        let mut end = 0;

        for (place, letter) in word.char_indices() {
            let adds = folded(letter.encode_utf8(&mut [0; 4])).len();

            if covered >= length && adds > 0 {
                break;
            }

            covered += adds;
            end = place + letter.len_utf8();
        }

        found.push(start..start + end);
    }

    found
}

fn without_article(word: &str) -> &str {
    word.strip_prefix(ARTICLE)
        .filter(|rest| rest.chars().nth(1).is_some())
        .unwrap_or(word)
}

fn bit_of(letter: char) -> u64 {
    1 << (u32::from(letter) % u64::BITS)
}

fn is_part_of_a_written_word(letter: char) -> bool {
    let mut bytes = [0; 4];

    is_of_a_word(letter) || folded(letter.encode_utf8(&mut bytes)).is_empty()
}

fn best_of(text: &str, sought: &str) -> Option<bool> {
    let mut begun = false;

    for word in text.split(' ') {
        let rest = word
            .strip_prefix(sought)
            .or_else(|| without_article(word).strip_prefix(without_article(sought)));

        match rest {
            Some("") => return Some(true),
            Some(_) => begun = true,
            None => {}
        }
    }

    begun.then_some(false)
}

#[cfg(test)]
mod tests {
    use super::marked;

    fn shown<'a>(name: &'a str, sought: &str) -> Vec<&'a str> {
        marked(name, sought)
            .into_iter()
            .map(|range| &name[range])
            .collect()
    }

    #[test]
    fn what_matches_is_marked_in_the_name_as_it_is_written() {
        assert_eq!(shown("Grüner Apfel", "gru apf"), ["Grü", "Apf"]);
        assert_eq!(shown("große Augen", "gross"), ["groß"]);
        assert_eq!(shown("woman’s hat", "womans"), ["woman’s"]);
        assert_eq!(shown("قَلْب أحمر", "قلب"), ["قَلْب"]);
        assert_eq!(shown("القلب", "قلب"), ["القلب"]);
        assert_eq!(shown("قلب", "القلب"), ["قلب"]);
        assert_eq!(shown("red heart", "xyz"), Vec::<&str>::new());
    }
}
