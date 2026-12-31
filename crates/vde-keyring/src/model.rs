use std::{cmp::Reverse, collections::BTreeMap, ops::Range};

use vde_vault::{Id, Item, Listed, Outcome, PASSING, Place, Read, Ring};

pub const NOBODY: [&str; 3] = ["", "?", "next to us"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub id: String,
    pub keeps: usize,
    pub may_read: usize,
    used: usize,
    latest: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Held<'a> {
    pub ring: &'a Ring,
    pub item: &'a Item,
}

impl Held<'_> {
    pub fn place(self) -> Place {
        Place {
            ring: self.ring.id.clone(),
            item: self.item.id,
        }
    }
}

pub fn everything<'a>(listed: &'a Listed, gone: &'a [Place]) -> impl Iterator<Item = Held<'a>> {
    listed
        .rings
        .iter()
        .flat_map(|ring| ring.items.iter().map(move |item| Held { ring, item }))
        .filter(|held| !gone.contains(&held.place()))
}

pub fn held<'a>(listed: &'a Listed, place: &Place) -> Option<Held<'a>> {
    let ring = listed.rings.iter().find(|ring| ring.id == place.ring)?;
    let item = ring.items.iter().find(|item| item.id == place.item)?;

    Some(Held { ring, item })
}

pub fn lately_held<'a>(listed: &'a Listed, gone: &[Place], id: Id) -> Option<Held<'a>> {
    listed
        .rings
        .iter()
        .filter(|ring| ring.id != PASSING)
        .flat_map(|ring| ring.items.iter().map(move |item| Held { ring, item }))
        .find(|held| held.item.id == id && !gone.contains(&held.place()))
}

pub fn kept_by<'a>(listed: &'a Listed, gone: &'a [Place], program: &str) -> Vec<Held<'a>> {
    everything(listed, gone)
        .filter(|held| held.item.by == program)
        .collect()
}

pub fn allowed_to<'a>(listed: &'a Listed, gone: &'a [Place], program: &str) -> Vec<Held<'a>> {
    everything(listed, gone)
        .filter(|held| held.item.by != program && held.item.readers.contains_key(program))
        .collect()
}

pub fn lately_of<'a>(listed: &'a Listed, program: &str) -> Vec<&'a Read> {
    listed
        .lately
        .iter()
        .filter(|read| read.program == program)
        .collect()
}

pub fn who_came_for<'a>(listed: &'a Listed, gone: &[Place], program: &str) -> Vec<&'a Read> {
    listed
        .lately
        .iter()
        .filter(|read| {
            lately_held(listed, gone, read.item).is_some_and(|held| held.item.by == program)
        })
        .collect()
}

pub fn programs(listed: &Listed, gone: &[Place]) -> Vec<Program> {
    let mut all: BTreeMap<&str, Program> = BTreeMap::new();

    fn entered<'a, 'b>(all: &'b mut BTreeMap<&'a str, Program>, id: &'a str) -> &'b mut Program {
        all.entry(id).or_insert_with(|| Program {
            id: id.to_owned(),
            keeps: 0,
            may_read: 0,
            used: 0,
            latest: 0,
        })
    }

    for held in everything(listed, gone) {
        let program = entered(&mut all, &held.item.by);

        program.keeps += 1;
        program.latest = program.latest.max(held.item.changed);

        for reader in held.item.readers.keys().filter(|by| **by != held.item.by) {
            entered(&mut all, reader).may_read += 1;
        }
    }

    for read in &listed.lately {
        let program = entered(&mut all, &read.program);

        program.latest = program.latest.max(read.at);
        program.used += usize::from(read.came_of_it == Outcome::Read);
    }

    for name in listed.rules.keys() {
        entered(&mut all, name);
    }

    let mut all: Vec<Program> = all.into_values().collect();

    all.sort_by_cached_key(|program| {
        (
            program.keeps == 0,
            Reverse(program.used),
            Reverse(program.latest),
            program.id.to_lowercase(),
        )
    });
    all
}

pub fn part_found(text: &str, sought: &str) -> Option<Range<usize>> {
    let sought: Vec<char> = sought.chars().flat_map(char::to_lowercase).collect();

    if sought.is_empty() {
        return None;
    }

    text.char_indices().find_map(|(from, _)| {
        let mut left = sought.iter();

        let mut wanted = left.next();

        for (at, letter) in text[from..].char_indices() {
            for lower in letter.to_lowercase() {
                if wanted != Some(&lower) {
                    return None;
                }

                wanted = left.next();
            }

            if wanted.is_none() {
                return Some(from..from + at + letter.len_utf8());
            }
        }

        None
    })
}

pub fn found<'a>(
    listed: &'a Listed,
    gone: &'a [Place],
    sought: &str,
    called: impl Fn(&str) -> String,
) -> Vec<Held<'a>> {
    let holds = |text: &str| part_found(text, sought).is_some();

    everything(listed, gone)
        .filter(|held| {
            holds(&held.item.label)
                || holds(&called(&held.item.by))
                || held
                    .item
                    .attributes
                    .iter()
                    .filter(|(name, _)| !is_of_the_machine(name))
                    .any(|(name, value)| holds(name) || holds(value))
        })
        .collect()
}

pub fn is_of_the_machine(attribute: &str) -> bool {
    attribute.starts_with("xdg:")
}

#[cfg(test)]
mod tests {
    use vde_vault::{Id, Item, Listed, Outcome, Read, Ring, Rule};

    use super::{found, part_found, programs};

    fn item(id: u64, label: &str, by: &str) -> Item {
        Item {
            id: Id(id),
            label: label.to_owned(),
            by: by.to_owned(),
            attributes: [("server".to_owned(), "imap.example.org".to_owned())].into(),
            ..Item::default()
        }
    }

    fn read(at: u64, program: &str, id: u64, came_of_it: Outcome) -> Read {
        Read {
            at,
            program: program.to_owned(),
            item: Id(id),
            label: String::new(),
            came_of_it,
        }
    }

    fn listed() -> Listed {
        Listed {
            rings: vec![Ring {
                id: "login".to_owned(),
                items: vec![
                    item(1, "Mail password", "/usr/bin/thunderbird"),
                    item(2, "Calendar", "/usr/bin/thunderbird"),
                    item(3, "Token for github.com", "/usr/bin/gh"),
                    item(4, "Wi-Fi", "/usr/bin/network"),
                ],
                ..Ring::default()
            }],
            lately: vec![
                read(90, "/usr/bin/firefox", 1, Outcome::PersonSaidNo),
                read(80, "/usr/bin/gh", 3, Outcome::Read),
                read(70, "/usr/bin/gh", 3, Outcome::Read),
                read(60, "/usr/bin/thunderbird", 1, Outcome::Read),
            ],
            rules: [("/usr/bin/discord".to_owned(), Rule::Never)].into(),
            ..Listed::default()
        }
    }

    #[test]
    fn programs_that_keep_something_come_first_and_among_them_the_most_used() {
        let order: Vec<(String, usize)> = programs(&listed(), &[])
            .into_iter()
            .map(|program| (program.id, program.keeps))
            .collect();

        assert_eq!(
            order,
            [
                ("/usr/bin/gh", 1),
                ("/usr/bin/thunderbird", 2),
                ("/usr/bin/network", 1),
                ("/usr/bin/firefox", 0),
                ("/usr/bin/discord", 0),
            ]
            .map(|(id, keeps)| (id.to_owned(), keeps))
        );
    }

    #[test]
    fn what_is_sought_is_found_in_names_programs_and_details_and_the_part_is_told() {
        let called = |program: &str| program.rsplit('/').next().unwrap_or_default().to_owned();
        let listed = listed();

        let names = |sought: &str| {
            found(&listed, &[], sought, called)
                .into_iter()
                .map(|held| held.item.label.clone())
                .collect::<Vec<_>>()
        };

        assert_eq!(names("GIT"), ["Token for github.com"]);
        assert_eq!(names("thunder"), ["Mail password", "Calendar"]);
        assert_eq!(names("imap.example").len(), 4);
        assert!(names("gym").is_empty());
        assert_eq!(part_found("Token for GitHub", "git"), Some(10..13));
        assert_eq!(part_found("Überweisung", "über"), Some(0..5));
        assert_eq!(part_found("Mail", "mail box"), None);
        assert_eq!(part_found("Mail", ""), None);
    }
}
