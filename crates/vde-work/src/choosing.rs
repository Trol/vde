use std::{io, path::PathBuf};

use serde::{Deserialize, Serialize};
use vde_programs::Mimes;

use crate::{
    asking::{Asked, answered_by},
    said::{heard, told},
};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Wanted {
    Files { several: bool },
    Folders { several: bool },
    ANewFile { name: String },
    AFolderFor { names: Vec<PathBuf> },
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Rule {
    Named(String),
    OfAKind(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Sort {
    pub name: String,
    pub rules: Vec<Rule>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Ask {
    pub id: String,
    pub text: String,
    pub options: Vec<(String, String)>,
    pub answer: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Choosing {
    pub title: String,
    pub accept: Option<String>,
    pub wanted: Wanted,
    pub folder: Option<PathBuf>,
    pub chosen: Option<PathBuf>,
    pub sorts: Vec<Sort>,
    pub sort: usize,
    pub asks: Vec<Ask>,
    pub parent: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Chosen {
    pub paths: Vec<PathBuf>,
    pub sort: Option<usize>,
    pub answers: Vec<(String, String)>,
}

impl Ask {
    pub const YES: &str = "true";
    pub const NO: &str = "false";

    pub const fn is_yes_or_no(&self) -> bool {
        self.options.is_empty()
    }
}

impl Default for Choosing {
    fn default() -> Self {
        Self {
            title: String::new(),
            accept: None,
            wanted: Wanted::Files { several: false },
            folder: None,
            chosen: None,
            sorts: Vec::new(),
            sort: 0,
            asks: Vec::new(),
            parent: None,
        }
    }
}

impl Choosing {
    pub const ASKED_BY: &str = "--choose";

    pub fn put(&self, asked: &Asked) -> io::Result<Option<Chosen>> {
        const FILES: &str = "vde-files";

        let mut told = Vec::new();

        self.told(&mut told)?;

        answered_by(FILES, [Self::ASKED_BY.to_owned()], &told, asked)?
            .map_or(Ok(None), |answer| Chosen::answered(&answer))
    }

    pub fn heard(source: impl io::Read) -> io::Result<Self> {
        heard(source)
    }

    pub fn told(&self, to: impl io::Write) -> io::Result<()> {
        told(self, to)
    }
}

impl Chosen {
    fn answered(answer: &[u8]) -> io::Result<Option<Self>> {
        if answer.is_empty() {
            return Ok(None);
        }

        Self::heard(answer).map(Some)
    }

    pub fn heard(source: impl io::Read) -> io::Result<Self> {
        heard(source)
    }

    pub fn told(&self, to: impl io::Write) -> io::Result<()> {
        told(self, to)
    }
}

impl Sort {
    pub fn takes(&self, name: &str, kind: &str, mimes: &Mimes) -> bool {
        self.rules.iter().any(|rule| match rule {
            Rule::Named(pattern) => is_named_as(pattern, name),
            Rule::OfAKind(wanted) => match wanted.strip_suffix("/*") {
                Some("*") => true,
                Some(family) => kind
                    .split_once('/')
                    .is_some_and(|(of_a_kind, _)| of_a_kind == family),

                None => {
                    let wanted = mimes.known_as(wanted);

                    mimes
                        .lineage(kind)
                        .iter()
                        .any(|kind| mimes.known_as(kind) == wanted)
                }
            },
        })
    }
}

fn is_named_as(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();

    matches(&pattern, &name)
}

fn matches(pattern: &[char], name: &[char]) -> bool {
    let (mut at, mut read) = (0, 0);
    let mut after_a_star = None;

    while read < name.len() {
        let step = match pattern.get(at) {
            Some('*') => {
                after_a_star = Some((at + 1, read));
                at += 1;
                continue;
            }

            Some('?') => Some(1),
            Some('[') => one_of(&pattern[at..], name[read]),
            Some(letter) => (*letter == name[read]).then_some(1),
            None => None,
        };

        if let Some(step) = step {
            at += step;
            read += 1;
        } else if let Some((from, taken)) = after_a_star {
            after_a_star = Some((from, taken + 1));
            at = from;
            read = taken + 1;
        } else {
            return false;
        }
    }

    pattern[at..].iter().all(|letter| *letter == '*')
}

fn one_of(class: &[char], letter: char) -> Option<usize> {
    let is_turned = matches!(class.get(1), Some('!' | '^'));
    let first = 1 + usize::from(is_turned);
    let end = first
        + 1
        + class
            .get(first + 1..)?
            .iter()
            .position(|letter| *letter == ']')?;

    let within = &class[first..end];
    let mut holds = false;
    let mut at = 0;

    while at < within.len() {
        if let [from, '-', to, ..] = within[at..] {
            holds |= (from..=to).contains(&letter);
            at += 3;
        } else {
            holds |= within[at] == letter;
            at += 1;
        }
    }

    (holds != is_turned).then_some(end + 1)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use vde_programs::Mimes;

    use super::{Ask, Choosing, Chosen, Rule, Sort, Wanted, is_named_as};

    #[test]
    fn a_name_is_held_to_a_pattern() {
        for (pattern, name, is_so) in [
            ("*", "anything", true),
            ("*.png", "a.png", true),
            ("*.png", "a.png.txt", false),
            ("*.[pP][nN][gG]", "a.PNG", true),
            ("*.[!p]ng", "a.png", false),
            ("*.[!p]ng", "a.dng", true),
            ("page-[0-9]?.txt", "page-07.txt", true),
            ("page-[0-9]?.txt", "page-x7.txt", false),
            ("a*b*c", "a--b--b-c", true),
            ("a*b*c", "a--b--b-", false),
            ("[", "[", false),
            ("", "", true),
            ("", "a", false),
        ] {
            assert_eq!(is_named_as(pattern, name), is_so, "{pattern} {name}");
        }
    }

    #[test]
    fn a_sort_takes_what_one_of_its_rules_does() {
        let sort = |rule| Sort {
            name: String::new(),
            rules: vec![rule],
        };
        let mimes = Mimes::default();
        let kind = |kind: &str| Rule::OfAKind(kind.to_owned());

        assert!(sort(kind("image/*")).takes("a", "image/png", &mimes));
        assert!(!sort(kind("image/*")).takes("a", "text/plain", &mimes));
        assert!(sort(kind("text/plain")).takes("a", "text/plain", &mimes));
        assert!(sort(Rule::Named("*.txt".to_owned())).takes("a.txt", "x/y", &mimes));
        assert!(!Sort::default().takes("a", "text/plain", &mimes));
    }

    #[test]
    fn what_is_asked_and_what_is_answered_arrive_as_they_were() {
        let asked = Choosing {
            title: "Open".to_owned(),
            wanted: Wanted::AFolderFor {
                names: vec![PathBuf::from("a"), PathBuf::from("b")],
            },
            asks: vec![Ask {
                id: "id".to_owned(),
                ..Ask::default()
            }],
            ..Choosing::default()
        };
        let chosen = Chosen {
            paths: vec![PathBuf::from("/a")],
            sort: Some(1),
            answers: vec![("id".to_owned(), Ask::YES.to_owned())],
        };
        let (mut first, mut second) = (Vec::new(), Vec::new());

        asked.told(&mut first).unwrap();
        chosen.told(&mut second).unwrap();

        assert_eq!(Choosing::heard(first.as_slice()).unwrap(), asked);
        assert_eq!(Chosen::heard(second.as_slice()).unwrap(), chosen);
        assert!(Chosen::heard([].as_slice()).is_err());
    }

    #[test]
    fn who_closes_the_window_without_an_answer_chose_nothing() {
        assert_eq!(Chosen::answered(&[]).unwrap(), None);
        assert!(Chosen::answered(&[7]).is_err());
    }
}
