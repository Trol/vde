use std::collections::HashSet;

use jiff::{Timestamp, ZonedDateTime};
use vde_connections::head;
use vde_core::{Picture, Pixels, Size};
use vde_dates::Dates;
use vde_status::{Image, Missed, Notice, Notices};
use vde_toolkit::{
    Act, Art, Caption, Cut, Element, Leaf, News, Post, Setting, Sign, Told, Tone, Weight,
    config::Notifications,
    widgets::{Icon, named},
};
use vde_words::common;

use crate::{Message, words};

pub const NAME: &str = "missed";

#[derive(Clone, Debug)]
pub enum Asked {
    Heard(Option<Missed>),
    Clear(Vec<u32>),
    Choose(u32, String),
    Turn(String),
}

#[derive(Debug, Default)]
pub struct Basket {
    notices: Option<Notices>,
    count: Option<usize>,
    kept: Vec<Kept>,
    opened: HashSet<String>,
}

#[derive(Debug)]
struct Kept {
    notice: Notice,
    picture: Option<Picture>,
    badge: Option<Picture>,
}

impl From<Notice> for Kept {
    fn from(mut notice: Notice) -> Self {
        let picture = notice.image.take().and_then(picture_of);
        let badge = notice.badge.take().and_then(picture_of);

        Self {
            notice,
            picture,
            badge,
        }
    }
}

impl Basket {
    pub fn watch(&mut self, post: &Post<Message>) {
        let post = post.clone();

        self.notices = Some(Notices::watched(move |missed| {
            post.send(Message::Missed(Asked::Heard(missed)))
        }));
    }

    pub fn says(&self) -> Option<Notices> {
        self.notices.clone()
    }

    pub fn turned(&mut self, is_open: bool) {
        if let Some(notices) = &self.notices {
            notices.look(is_open);
        }

        if !is_open {
            self.kept.clear();
            self.opened.clear();
        }
    }

    pub fn take(&mut self, asked: Asked) {
        match (asked, &self.notices) {
            (Asked::Heard(missed), _) => {
                self.count = missed.as_ref().map(|missed| missed.count);
                self.kept = missed
                    .into_iter()
                    .flat_map(|missed| missed.notices)
                    .map(Kept::from)
                    .collect();
            }

            (Asked::Turn(program), _) => {
                if !self.opened.remove(&program) {
                    self.opened.insert(program);
                }
            }

            (Asked::Clear(ids), Some(notices)) => notices.clear(ids),
            (Asked::Choose(id, action), Some(notices)) => notices.choose(id, action),
            _ => {}
        }
    }

    pub fn signs(&self, is_quiet: bool) -> Vec<Told<Message>> {
        let Some(count) = self.count else {
            return Vec::new();
        };
        let told = match (count, is_quiet) {
            (0, false) => common::notifications().to_owned(),
            (0, true) => words::notifications_quiet().to_owned(),
            (count, false) => words::missed(count),
            (count, true) => words::missed_quietly(count),
        };

        let sign = Sign {
            tone: if count > 0 && !is_quiet {
                Tone::Accent
            } else {
                Tone::Faint
            },
            ..Sign::of(if is_quiet { Icon::Hushed } else { Icon::Bell })
        };
        let count = (count > 0).then(|| Told::Count {
            text: count.to_string(),
            is_quiet,
        });

        [Told::Sign(sign, told)].into_iter().chain(count).collect()
    }

    pub fn leaf(
        &self,
        wanted: &Notifications,
        now: &ZonedDateTime,
        dates: &Dates,
        calendar: Element<Message>,
    ) -> Leaf<Message> {
        const WIDE: f32 = 384.0;
        const TALLEST: f32 = 900.0;
        const TALLEST_LIST: f32 = 440.0;

        let is_quiet = wanted.is_quiet;
        let is_kept = self.count.is_some();
        let clear = (!self.kept.is_empty()).then(|| {
            let all = self.kept.iter().map(|kept| kept.notice.id).collect();

            Element::link(words::clear_all(), Message::Missed(Asked::Clear(all)))
        });
        let listed = if self.kept.is_empty() {
            Element::Hollow(
                Icon::Bell,
                words::nothing_new().to_owned(),
                words::what_you_miss().to_owned(),
            )
        } else {
            let groups = self
                .by_program()
                .into_iter()
                .map(|(program, kept)| self.group_of(program, &kept, wanted, now, dates))
                .collect();

            Element::no_taller_than(TALLEST_LIST, "missed", Element::column(groups))
        };

        let quiet = Element::setting(
            common::do_not_disturb(),
            words::only_urgent(),
            Setting::Switch {
                is_on: is_quiet,
                turned: Message::Quiet(!is_quiet),
            },
            None,
        );
        let never_shown = self
            .kept
            .iter()
            .filter(|kept| kept.notice.was_never_shown)
            .count();
        let waits = (is_quiet && never_shown > 0).then(|| {
            let told = words::waiting(never_shown);
            let sign = Element::Sign(Sign {
                tone: Tone::Accent,
                ..Sign::of(Icon::Hushed)
            });

            Element::row(vec![sign, Element::text(told)])
        });

        let of_notices = is_kept
            .then(|| {
                [
                    head(common::notifications(), clear),
                    listed,
                    Element::Rule,
                    quiet,
                ]
                .into_iter()
                .chain(waits)
                .chain([Element::Rule])
            })
            .into_iter()
            .flatten();

        Leaf {
            view: Element::column(of_notices.chain([calendar]).collect()),
            wide: WIDE,
            tallest: TALLEST,
        }
    }

    fn group_of(
        &self,
        program: &str,
        kept: &[&Kept],
        wanted: &Notifications,
        now: &ZonedDateTime,
        dates: &Dates,
    ) -> Element<Message> {
        const BETWEEN: f32 = 6.0;

        let name = name_of(program);
        let is_open = self.opened.contains(program);
        let hidden = kept.len().saturating_sub(1);

        let turn = (hidden > 0).then(|| {
            let (text, icon) = if is_open {
                (words::show_less().to_owned(), Icon::Up)
            } else {
                (words::more_notices(hidden), Icon::Down)
            };

            (
                text,
                Some(icon),
                Message::Missed(Asked::Turn(program.to_owned())),
            )
        });
        let ids = kept.iter().map(|kept| kept.notice.id).collect();

        let caption = Element::Caption(Box::new(Caption {
            key: named(("missed", program)),
            is_a_card: false,
            icon: kept.iter().find_map(|kept| kept.badge.clone()),
            name: name.to_owned(),
            count: 0,
            turn,
            is_silenced: wanted.is_silenced(program),
            cleared: Message::Missed(Asked::Clear(ids)),
            told: words::clear_all_of(name),
            hovered: None,
        }));
        let shown = if is_open { kept.len() } else { 1 };
        let cards = kept
            .iter()
            .take(shown)
            .enumerate()
            .flat_map(|(place, kept)| {
                let under = usize::from(!is_open && hidden > 0);
                let card = card_of(kept, under, now, dates);

                (place > 0)
                    .then(|| Element::gap(BETWEEN))
                    .into_iter()
                    .chain([card])
            });

        Element::stacked(std::iter::once(caption).chain(cards).collect())
    }

    fn by_program(&self) -> Vec<(&str, Vec<&Kept>)> {
        let mut programs: Vec<(&str, Vec<&Kept>)> = Vec::new();

        for kept in self.kept.iter().rev() {
            let program = kept.notice.program.as_str();

            match programs.iter_mut().find(|(known, _)| *known == program) {
                Some((_, of_the_program)) => of_the_program.push(kept),
                None => programs.push((program, vec![kept])),
            }
        }

        programs
    }
}

fn name_of(program: &str) -> &str {
    if program.is_empty() {
        words::others()
    } else {
        program
    }
}

fn card_of(kept: &Kept, under: usize, now: &ZonedDateTime, dates: &Dates) -> Element<Message> {
    const DEFAULT: &str = "default";
    const REPLY: &str = "inline-reply";
    const MOST_BUTTONS: usize = 4;

    let notice = &kept.notice;
    let id = notice.id;
    let is_untitled = notice.summary.is_empty();

    let title = if is_untitled {
        &notice.program
    } else {
        &notice.summary
    };
    let chosen = |key: &str| Message::Missed(Asked::Choose(id, key.to_owned()));
    let buttons: Vec<&(String, String)> = notice
        .actions
        .iter()
        .filter(|(key, _)| key != DEFAULT && key != REPLY)
        .take(MOST_BUTTONS)
        .collect();
    let is_a_question = buttons.len() > 1 && !notice.is_urgent;

    let acts = buttons
        .into_iter()
        .enumerate()
        .map(|(place, (key, name))| Act {
            text: name.clone(),
            icon: None,
            is_the_icon_alone: false,
            weight: if place == 0 && is_a_question {
                Weight::Filled
            } else {
                Weight::Plain
            },
            means: chosen(key),
        })
        .collect();
    let pressed = notice
        .actions
        .iter()
        .any(|(key, _)| key == DEFAULT)
        .then(|| chosen(DEFAULT));

    Element::News(Box::new(News {
        cut: Cut::Kept,
        is_urgent: notice.is_urgent,
        age: told_when(notice.came, now, dates),
        body: notice.body.clone(),
        art: kept.picture.clone().map(|picture| Art {
            picture,
            is_wide: false,
        }),
        acts,
        under,
        pressed,
        ..News::of(
            named(("kept", id)),
            title.as_str(),
            Message::Missed(Asked::Clear(vec![id])),
        )
    }))
}

fn told_when(came: u64, now: &ZonedDateTime, dates: &Dates) -> String {
    let came = i64::try_from(came)
        .ok()
        .and_then(|came| Timestamp::from_second(came).ok())
        .map(|came| came.to_zoned_datetime(now.time_zone().clone()));
    let Some(came) = came else {
        return String::new();
    };

    let (day, time) = (came.date(), dates.time(came.time()));

    if day == now.date() {
        time
    } else if Some(day) == now.date().yesterday().ok() {
        words::yesterday_at(time)
    } else {
        format!("{} {time}", dates.day_and_month_in_short(day))
    }
}

pub fn picture_of(image: Image) -> Option<Picture> {
    let pixels = Pixels {
        size: Size {
            width: image.width,
            height: image.height,
        },
        bytes: image.bytes,
    };
    let needed = Pixels::clear(pixels.size).bytes.len();

    (needed > 0 && needed == pixels.bytes.len()).then(|| pixels.into())
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use vde_dates::Dates;
    use vde_status::{Missed, Notice};
    use vde_toolkit::{Element, Told, config::Notifications, widgets::Icon};

    use super::{Asked, Basket, told_when};
    use crate::Message;

    fn notice(id: u32, program: &str) -> Notice {
        Notice {
            id,
            program: program.to_owned(),
            ..Notice::default()
        }
    }

    #[test]
    fn what_was_missed_is_put_together_by_program_with_the_last_first() {
        let mut basket = Basket::default();

        assert!(basket.signs(false).is_empty());

        basket.take(Asked::Heard(Some(Missed {
            count: 4,
            notices: vec![
                notice(1, "Mail"),
                notice(2, "Chat"),
                notice(3, "Mail"),
                notice(4, "Chat"),
            ],
        })));

        let programs: Vec<(&str, Vec<u32>)> = basket
            .by_program()
            .into_iter()
            .map(|(program, kept)| (program, kept.iter().map(|kept| kept.notice.id).collect()))
            .collect();
        let signs = basket.signs(true);
        let Some((Told::Sign(sign, told), Told::Count { text, is_quiet })) =
            signs.first().zip(signs.get(1))
        else {
            panic!("the bell and how many wait are not both there");
        };

        assert_eq!(programs, [("Chat", vec![4, 2]), ("Mail", vec![3, 1])]);
        assert_eq!(sign.icon, Icon::Hushed);
        assert_eq!((text.as_str(), *is_quiet), ("4", true));
        assert_eq!(told, "4 notifications were missed, quiet");
    }

    #[test]
    fn a_group_is_closed_until_it_is_opened_and_then_shows_every_one_of_its_program() {
        let mut basket = Basket::default();
        let now = date(2026, 3, 5).at(12, 0, 0, 0).in_tz("UTC").unwrap();
        let shown = |basket: &Basket| {
            let leaf = basket.leaf(
                &Notifications::default(),
                &now,
                &Dates::default(),
                Element::Spread,
            );

            cards_in(&leaf.view)
        };

        basket.take(Asked::Heard(Some(Missed {
            count: 3,
            notices: vec![notice(1, "Chat"), notice(2, "Chat"), notice(3, "Mail")],
        })));

        assert_eq!(shown(&basket), 2);

        basket.take(Asked::Turn("Chat".to_owned()));

        assert_eq!(shown(&basket), 3);
    }

    fn cards_in(element: &Element<Message>) -> usize {
        match element {
            Element::Several(_, all) => all.iter().map(cards_in).sum(),
            Element::Low(_, _, inner) => cards_in(inner),
            Element::News(_) => 1,
            _ => 0,
        }
    }

    #[test]
    fn a_notice_of_today_is_told_by_its_time_alone() {
        let at = |day, hour| date(2026, 3, day).at(hour, 4, 0, 0).in_tz("UTC").unwrap();
        let now = at(5, 12);

        let told = |day, hour| {
            told_when(
                at(day, hour).timestamp().as_second() as u64,
                &now,
                &Dates::default(),
            )
        };

        assert_eq!(told(5, 7), "07:04");
        assert_eq!(told(4, 23), "Yesterday 23:04");
        assert_eq!(told(1, 9), "1 Mar 09:04");
    }
}
