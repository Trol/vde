use std::{path::PathBuf, rc::Rc, sync::Arc, thread};

use vde_toolkit::{Desk, Element, Said, Setting, Tone, Typing, widgets::Icon};
use vde_work::{Checksum, Error, Going};

use crate::{
    doing::Deed,
    files::{Files, Message},
    properties::{Asked, Properties},
    words,
};

#[derive(Clone, Debug)]
pub enum Sum {
    Work,
    IsAt(u64, f32),
    Is(u64, Option<Checksum>),
    Failed(u64, String),
    Given(String),
    Copy,
}

#[derive(Debug, Default)]
pub enum Known {
    #[default]
    NotYet,
    Working(f32),
    Is(Checksum),
}

#[derive(Debug, Default)]
pub struct Checked {
    pub known: Known,
    pub given: String,
}

impl Checked {
    pub const fn is_known(&self) -> bool {
        matches!(self.known, Known::Is(_))
    }
}

impl Files {
    pub fn check_the_sum(&mut self, asked: Sum, desk: &mut Desk<Message>) {
        let number = self.doing.about.number;
        let Some(Properties { checked, .. }) = &mut self.doing.properties else {
            return;
        };

        match asked {
            Sum::Work => {
                if let [one] = self.doing.about.all.as_slice() {
                    checked.known = Known::Working(0.0);
                    self.doing.summing = Some(worked_out(one.path.clone(), number, desk));
                }
            }

            Sum::IsAt(of, share) if of == number => {
                if matches!(checked.known, Known::Working(_)) {
                    checked.known = Known::Working(share);
                }
            }

            Sum::Is(of, sum) if of == number => {
                checked.known = sum.map_or(Known::NotYet, Known::Is);
            }

            Sum::Failed(of, why) if of == number => {
                checked.known = Known::NotYet;
                desk.say(why);
            }

            Sum::Given(given) => checked.given = given,

            Sum::Copy => {
                if let Known::Is(sum) = &checked.known {
                    desk.copy(sum.to_string());
                    self.doing.note_copied();
                }
            }

            Sum::IsAt(..) | Sum::Is(..) | Sum::Failed(..) => {}
        }
    }
}

fn worked_out(path: PathBuf, number: u64, desk: &Desk<Message>) -> Arc<Going> {
    let (says, ends) = (desk.post(), desk.post());
    let going = Arc::new(Going::new(move |told| {
        let share = told.done as f32 / told.whole.max(1) as f32;

        says.send(means(Sum::IsAt(number, share)));
    }));
    let goes = Arc::clone(&going);

    thread::spawn(move || {
        ends.send(means(match Checksum::of(&path, &goes) {
            Ok(sum) => Sum::Is(number, Some(sum)),
            Err(Error::Stopped) => Sum::Is(number, None),
            Err(error) => Sum::Failed(number, error.told()),
        }))
    });
    going
}

const fn means(sum: Sum) -> Message {
    Message::Do(Deed::Properties(Asked::Sum(sum)))
}

pub fn rows(checked: &Checked) -> Vec<Element<Message>> {
    const NAME: &str = "SHA-256";
    const AROUND: f32 = 6.0;

    match &checked.known {
        Known::NotYet => vec![Element::Snug(vec![Element::setting(
            NAME,
            words::checksum_about(),
            Setting::Press {
                text: words::checksum_work_out().to_owned(),
                means: Some(means(Sum::Work)),
            },
            None,
        )])],

        Known::Working(share) => vec![Element::Snug(vec![Element::close(vec![
            Element::setting(
                NAME,
                "",
                Setting::Said(Said {
                    is_working: true,
                    ..Said::of(words::checksum_working())
                }),
                None,
            ),
            Element::Progress(*share),
        ])])],

        Known::Is(sum) => {
            let said = sum.to_string();
            let (first, second) = said.split_at(said.len() / 2);

            vec![
                Element::Snug(vec![Element::around(
                    0.0,
                    AROUND,
                    Element::row(vec![
                        Element::close(vec![Element::text(first), Element::text(second)]),
                        Element::Spread,
                        Element::icon(Icon::Copy, Some(means(Sum::Copy))),
                    ]),
                )]),
                Element::gap(6.0),
                Element::Typing(Typing {
                    key: "checksum".to_owned(),
                    text: checked.given.clone(),
                    unless_typed: words::checksum_given().to_owned(),
                    icon: None,
                    takes_the_keys: false,
                    is_wide: true,
                    selects: None,
                    typed: Rc::new(|given| means(Sum::Given(given))),
                    entered: None,
                }),
                compared(sum, &checked.given),
            ]
        }
    }
}

fn compared(sum: &Checksum, given: &str) -> Element<Message> {
    let (text, tone) = match given.parse::<Checksum>() {
        _ if given.trim().is_empty() => (words::checksum_compare(), Tone::Faint),
        Ok(given) if given == *sum => (words::checksum_same(), Tone::Success),
        Ok(_) => (words::checksum_other(), Tone::Danger),
        Err(_) => (words::checksum_none(), Tone::Faint),
    };

    Element::prose(text, tone)
}
