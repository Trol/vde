use jiff::{Timestamp, ZonedDateTime};
use vde_connections::{head, heading};
use vde_core::{Picture, Pixels, Size};
use vde_dates::Dates;
use vde_status::{Image, Missed, Notice, Notices};
use vde_toolkit::{Element, Leaf, News, Post, Setting, Sign, Tone, widgets::Icon};

use crate::Message;

pub const NAME: &str = "missed";

const SHOWN_WHOLE: usize = 4;

#[derive(Clone, Debug)]
pub enum Asked {
    Heard(Option<Missed>),
    Clear(Vec<u32>),
    Choose(u32, String),
}

#[derive(Debug, Default)]
pub struct Basket {
    notices: Option<Notices>,
    count: Option<usize>,
    kept: Vec<Kept>,
}

#[derive(Debug)]
struct Kept {
    notice: Notice,
    picture: Option<Picture>,
}

impl From<Notice> for Kept {
    fn from(mut notice: Notice) -> Self {
        let picture = notice.image.take().and_then(picture_of);

        Self { notice, picture }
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

            (Asked::Clear(ids), Some(notices)) => notices.clear(ids),
            (Asked::Choose(id, action), Some(notices)) => notices.choose(id, action),
            _ => {}
        }
    }

    pub fn sign(&self, is_quiet: bool) -> Option<(Sign<Message>, String)> {
        let count = self.count?;
        let how_many = match count {
            0 => "Notifications".to_owned(),
            1 => "One notification was missed".to_owned(),
            _ => format!("{count} notifications were missed"),
        };

        Some((
            Sign {
                text: if count > 0 {
                    count.to_string()
                } else {
                    String::new()
                },
                tone: if count > 0 { Tone::Plain } else { Tone::Faint },
                ..Sign::of(if is_quiet { Icon::Hushed } else { Icon::Bell })
            },
            if is_quiet {
                format!("{how_many}, quiet")
            } else {
                how_many
            },
        ))
    }

    pub fn leaf(
        &self,
        is_quiet: bool,
        now: &ZonedDateTime,
        dates: &Dates,
        calendar: Element<Message>,
    ) -> Leaf<Message> {
        const WIDE: f32 = 400.0;
        const TALLEST: f32 = 900.0;

        let clear = (!self.kept.is_empty()).then(|| {
            let all = self.kept.iter().map(|kept| kept.notice.id).collect();

            Element::link("Clear all", Message::Missed(Asked::Clear(all)))
        });
        let mut notices = vec![head("Notifications", clear)];

        if self.kept.is_empty() {
            notices.push(Element::toned("Nothing new", Tone::Faint));
        }

        for (program, kept) in self.by_program() {
            notices.extend(clear_all_of(program, &kept));
            notices.extend(kept.into_iter().map(|kept| card_of(kept, now, dates)));
        }

        let quiet = Element::setting(
            "Do not disturb",
            "Only urgent ones are shown",
            Setting::Switch {
                is_on: is_quiet,
                turned: Message::Quiet(!is_quiet),
            },
            None,
        );
        let is_kept = self.count.is_some();

        let of_notices = is_kept
            .then(|| [quiet, Element::Rule])
            .into_iter()
            .flatten();
        let notices = Element::column(notices);

        Leaf {
            view: Element::column(
                is_kept
                    .then(|| {
                        if self.kept.len() > SHOWN_WHOLE {
                            Element::scrolled("missed", notices)
                        } else {
                            notices
                        }
                    })
                    .into_iter()
                    .chain(of_notices)
                    .chain([calendar])
                    .collect(),
            ),
            wide: WIDE,
            tallest: TALLEST,
        }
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

fn clear_all_of(program: &str, kept: &[&Kept]) -> Option<Element<Message>> {
    let ids = kept.iter().map(|kept| kept.notice.id).collect();

    (kept.len() > 1).then(|| {
        Element::row(vec![
            heading(name_of(program)),
            Element::Spread,
            Element::icon(Icon::Close, Some(Message::Missed(Asked::Clear(ids))))
                .told(format!("Clear all of {}", name_of(program))),
        ])
    })
}

const fn name_of(program: &str) -> &str {
    if program.is_empty() {
        "Others"
    } else {
        program
    }
}

fn card_of(kept: &Kept, now: &ZonedDateTime, dates: &Dates) -> Element<Message> {
    let notice = &kept.notice;
    let came = told_when(notice.came, now, dates);
    let is_untitled = notice.summary.is_empty();

    News {
        picture: kept.picture.clone(),
        title: if is_untitled {
            notice.program.clone()
        } else {
            notice.summary.clone()
        },
        is_urgent: notice.is_urgent,
        told: if is_untitled || notice.program.is_empty() {
            came
        } else {
            format!("{} · {came}", notice.program)
        },
        body: notice.body.clone(),
        share: None,
        actions: notice
            .actions
            .iter()
            .map(|(key, name)| {
                (
                    name.clone(),
                    Message::Missed(Asked::Choose(notice.id, key.clone())),
                )
            })
            .collect(),
        dismissed: Message::Missed(Asked::Clear(vec![notice.id])),
    }
    .into()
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
        format!("Yesterday {time}")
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
    use vde_toolkit::widgets::Icon;

    use super::{Asked, Basket, told_when};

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

        assert!(basket.sign(false).is_none());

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
        let (sign, told) = basket.sign(true).unwrap();

        assert_eq!(programs, [("Chat", vec![4, 2]), ("Mail", vec![3, 1])]);
        assert_eq!((sign.icon, sign.text.as_str()), (Icon::Hushed, "4"));
        assert_eq!(told, "4 notifications were missed, quiet");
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
