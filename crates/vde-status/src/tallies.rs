use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
    thread,
};

use parking_lot::Mutex;
use zbus::{Connection, MatchRule, Message, block_on, message::Type};

use crate::{
    patience::Patience,
    said::{Said, taken},
    signals::Ears,
};

pub(crate) const LAUNCHER: &str = "com.canonical.Unity.LauncherEntry";
const MOST_TOLD: usize = 128;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub count: Option<u32>,
    pub percent: Option<u8>,
    pub is_urgent: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Tallies(Arc<Mutex<Book>>);

#[derive(Debug, Default)]
struct Book {
    all: BTreeMap<(String, String), Kept>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Kept {
    count: i64,
    shows_the_count: bool,
    progress: f64,
    shows_the_progress: bool,
    is_urgent: bool,
}

#[derive(Debug, PartialEq)]
enum News {
    Told {
        sender: String,
        program: String,
        said: Said,
    },
    Went(String),
}

impl Tally {
    const fn says_anything(&self) -> bool {
        self.count.is_some() || self.percent.is_some() || self.is_urgent
    }

    fn joined(self, other: Self) -> Self {
        Self {
            count: match (self.count, other.count) {
                (Some(one), Some(more)) => Some(one.saturating_add(more)),
                (one, more) => one.or(more),
            },
            percent: self
                .percent
                .min(other.percent)
                .or(self.percent)
                .or(other.percent),
            is_urgent: self.is_urgent || other.is_urgent,
        }
    }
}

impl Tallies {
    pub fn watched(told: impl Fn() + Send + 'static) -> Self {
        let tallies = Self::default();
        let kept = tallies.clone();

        thread::spawn(move || {
            let mut patience = Patience::default();

            loop {
                let _ = block_on(kept.listen(&told));

                if kept.forget_all() {
                    told();
                }

                thread::sleep(patience.waits());
            }
        });
        tallies
    }

    pub fn all(&self) -> HashMap<String, Tally> {
        self.0.lock().all()
    }

    async fn listen(&self, told: &impl Fn()) -> zbus::Result<()> {
        let connection = Connection::session().await?;

        let updates = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(LAUNCHER)
            .member("Update")
            .build()?;
        let owned = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender("org.freedesktop.DBus")
            .member("NameOwnerChanged")
            .build()?;

        let ears = Ears::open(&connection, [updates, owned]).await?;

        ears.hear(|heard| {
            if news_of(heard).is_some_and(|news| self.0.lock().takes(news)) {
                told();
            }

            true
        })
        .await;
        Ok(())
    }

    fn forget_all(&self) -> bool {
        let mut book = self.0.lock();

        let had_some = !book.all().is_empty();

        book.all.clear();
        had_some
    }
}

impl Book {
    fn all(&self) -> HashMap<String, Tally> {
        let mut all: HashMap<String, Tally> = HashMap::new();

        for ((_, program), kept) in &self.all {
            let tally = kept.tally();

            if tally.says_anything() {
                all.entry(program.clone())
                    .and_modify(|known| *known = known.joined(tally))
                    .or_insert(tally);
            }
        }

        all
    }

    fn takes(&mut self, news: News) -> bool {
        match news {
            News::Went(owner) => {
                let before = self.all.len();

                self.all.retain(|(sender, _), _| *sender != owner);
                self.all.len() != before
            }

            News::Told {
                sender,
                program,
                said,
            } => {
                let key = (sender, program);

                if self.all.len() >= MOST_TOLD && !self.all.contains_key(&key) {
                    return false;
                }

                let kept = self.all.entry(key).or_default();
                let before = kept.tally();

                kept.hears(&said);
                kept.tally() != before
            }
        }
    }
}

impl Kept {
    fn hears(&mut self, said: &Said) {
        let is_so = |key: &str| taken::<bool>(said, key);

        self.count = taken(said, "count").unwrap_or(self.count);
        self.shows_the_count = is_so("count-visible").unwrap_or(self.shows_the_count);
        self.progress = taken(said, "progress").unwrap_or(self.progress);
        self.shows_the_progress = is_so("progress-visible").unwrap_or(self.shows_the_progress);
        self.is_urgent = is_so("urgent").unwrap_or(self.is_urgent);
    }

    fn tally(&self) -> Tally {
        let count = u32::try_from(self.count).ok().filter(|count| *count > 0);
        let is_a_share = self.progress.is_finite();

        Tally {
            count: count.filter(|_| self.shows_the_count),
            percent: (self.shows_the_progress && is_a_share)
                .then(|| (self.progress.clamp(0.0, 1.0) * 100.0).round() as u8),
            is_urgent: self.is_urgent,
        }
    }
}

fn news_of(heard: &Message) -> Option<News> {
    let header = heard.header();

    if header.interface()?.as_str() == LAUNCHER {
        let (uri, said): (String, Said) = heard.body().deserialize().ok()?;

        return Some(News::Told {
            sender: header.sender()?.to_string(),
            program: program_of(&uri)?.to_owned(),
            said,
        });
    }

    let (name, _, new): (String, String, String) = heard.body().deserialize().ok()?;

    (name.starts_with(':') && new.is_empty()).then_some(News::Went(name))
}

pub(crate) fn address_of(program: &str) -> String {
    format!("application://{program}.desktop")
}

fn program_of(uri: &str) -> Option<&str> {
    const LONGEST: usize = 256;

    let entry = uri.strip_prefix("application://")?;
    let program = entry.strip_suffix(".desktop").unwrap_or(entry);

    (!program.is_empty() && program.len() <= LONGEST).then_some(program)
}

#[cfg(test)]
mod tests {
    use zbus::{OwnedVariant, Variant};

    use super::{Book, MOST_TOLD, News, Said, Tally, address_of, program_of};

    fn told(sender: &str, said: Vec<(&str, Variant<'static>)>) -> News {
        News::Told {
            sender: sender.to_owned(),
            program: "browser".to_owned(),
            said: said
                .into_iter()
                .map(|(key, value)| (key.to_owned(), OwnedVariant::try_from(value).unwrap()))
                .collect(),
        }
    }

    #[test]
    fn a_download_is_told_in_whole_steps_and_only_while_it_is_to_be_seen() {
        let mut book = Book::default();
        let progress = |share: f64| told(":1.5", vec![("progress", share.into())]);

        assert!(!book.takes(progress(0.25)));
        assert!(book.takes(told(":1.5", vec![("progress-visible", true.into())])));
        assert_eq!(book.all()["browser"].percent, Some(25));

        assert!(!book.takes(progress(0.2501)));
        assert!(book.takes(progress(7.0)));
        assert_eq!(book.all()["browser"].percent, Some(100));

        assert!(book.takes(progress(f64::NAN)));
        assert!(book.all().is_empty());
    }

    #[test]
    fn what_two_of_one_program_say_is_put_together_and_goes_with_them() {
        let mut book = Book::default();
        let unread = |sender, count: i64| {
            told(
                sender,
                vec![("count", count.into()), ("count-visible", true.into())],
            )
        };

        book.takes(unread(":1.5", 2));
        book.takes(unread(":1.6", 3));

        assert_eq!(book.all()["browser"].count, Some(5));
        assert!(book.takes(News::Went(":1.5".to_owned())));
        assert!(!book.takes(News::Went(":1.9".to_owned())));

        assert_eq!(
            book.all()["browser"],
            Tally {
                count: Some(3),
                ..Tally::default()
            }
        );
    }

    #[test]
    fn no_more_is_kept_than_there_is_room_for() {
        let mut book = Book::default();

        for sender in 0..2 * MOST_TOLD {
            book.takes(News::Told {
                sender: format!(":1.{sender}"),
                program: "flood".to_owned(),
                said: Said::new(),
            });
        }

        assert_eq!(book.all.len(), MOST_TOLD);
    }

    #[test]
    fn a_program_is_named_by_its_desktop_entry() {
        assert_eq!(program_of("application://firefox.desktop"), Some("firefox"));
        assert_eq!(program_of(&address_of("vde-files")), Some("vde-files"));
        assert_eq!(program_of("application://"), None);
        assert_eq!(program_of("file:///etc/passwd"), None);
    }
}
