mod error;
mod leave;
mod share;

use std::{
    env, io,
    process::ExitCode,
    rc::Rc,
    sync::mpsc::{Receiver, channel},
    thread,
};

use vde_core::{Chord, Key, Modifiers};
use vde_status::{Consent, Heard, Person, Reply};
use vde_toolkit::{App, Button, Command, Desk, Element, Item, Place, Tone, Typing, widgets::Icon};
use vde_work::{Granted, Leave, Shared, Sharing};

use crate::error::{Error, Result};

struct Asking {
    about: String,
    action: String,
    people: Vec<Person>,
    person: usize,
    reply: Reply,
    heard: Option<Receiver<Heard>>,
    wants: Option<(String, bool)>,
    typed: String,
    said: String,
    is_wrong: bool,
    is_over: bool,
}

#[derive(Clone, Debug)]
enum Message {
    Heard(Heard),
    Typed(String),
    Answer,
    As(usize),
    NotNow,
}

impl Asking {
    fn new(consent: Consent) -> Self {
        Self {
            about: consent.about,
            action: consent.action,
            people: consent.people,
            person: 0,
            reply: consent.reply,
            heard: Some(consent.heard),
            wants: None,
            typed: String::new(),
            said: String::new(),
            is_wrong: false,
            is_over: false,
        }
    }

    fn hear(&mut self, heard: Heard, desk: &mut Desk<Message>) {
        match heard {
            Heard::Wants { asked, is_secret } => {
                self.typed.clear();
                self.wants = Some((asked, is_secret));
            }

            Heard::Says(said) => self.said = said,
            Heard::Wrong => self.is_wrong = true,

            Heard::Unreachable(why) => {
                self.wants = None;
                self.is_wrong = false;
                self.said = format!("Nobody can be asked for a password here. {why}");
            }

            Heard::Over => {
                self.is_over = true;
                desk.close();
            }
        }
    }

    fn answer(&mut self) {
        if self.wants.take().is_some() {
            self.is_wrong = false;
            self.said.clear();
            self.reply.secret(std::mem::take(&mut self.typed));
        }
    }

    fn answers_as(&mut self, person: usize) {
        if let Some(other) = self.people.get(person).filter(|_| person != self.person) {
            self.reply.answers_as(other.clone());
            self.person = person;
            self.wants = None;
            self.typed.clear();
            self.said.clear();
            self.is_wrong = false;
        }
    }

    fn who(&self) -> Vec<Element<Message>> {
        let item = |(place, person): (usize, &Person)| {
            Element::Item(Item {
                icon: Some(if place == self.person {
                    Icon::Check
                } else {
                    Icon::Minus
                }),
                picture: None,
                text: person.name.clone(),
                tone: Tone::Plain,
                about: String::new(),
                is_chosen: place == self.person,
                means: Some(Message::As(place)),
                menu: None,
            })
        };

        if self.people.len() > 1 {
            self.people.iter().enumerate().map(item).collect()
        } else {
            Vec::new()
        }
    }

    fn asked(&self) -> Element<Message> {
        let mut parts = vec![
            Element::row(vec![
                Element::icon(Icon::Lock, None),
                Element::heading("A program asks for your consent"),
            ]),
            Element::prose(self.about.clone(), Tone::Plain),
            Element::prose(self.action.clone(), Tone::Faint),
        ];

        parts.extend(self.who());

        let (asked, is_secret) = self
            .wants
            .clone()
            .unwrap_or_else(|| ("Password".to_owned(), true));

        parts.push(Element::Typing(Typing {
            key: "secret".to_owned(),
            text: self.typed.clone(),
            unless_typed: asked.trim_end_matches(':').to_owned(),
            icon: Some(Icon::Lock),
            takes_the_keys: true,
            is_wide: true,
            is_secret,
            selects: None,
            typed: Rc::new(Message::Typed),
            entered: self.wants.is_some().then_some(Message::Answer),
        }));

        if self.is_wrong {
            parts.push(Element::toned("That was not it", Tone::Danger));
        }

        if !self.said.is_empty() {
            parts.push(Element::prose(self.said.clone(), Tone::Faint));
        }

        parts.push(Element::row(vec![
            Element::Spread,
            Element::button("Not now", Message::NotNow),
            Element::Button(Button {
                text: "Allow".to_owned(),
                icon: None,
                is_main: true,
                means: self.wants.is_some().then_some(Message::Answer),
            }),
        ]));

        Element::column(parts)
    }
}

impl App for Asking {
    type Message = Message;

    fn title(&self) -> String {
        "Consent".to_owned()
    }

    fn place(&self) -> Place {
        Place::Overlay
    }

    fn begin(&mut self, desk: &mut Desk<Message>) {
        let post = desk.post();

        if let Some(heard) = self.heard.take() {
            thread::spawn(move || {
                heard
                    .into_iter()
                    .take_while(|heard| post.send(Message::Heard(heard.clone())))
                    .for_each(drop);
            });
        }
    }

    fn view(&self) -> Element<Message> {
        const WIDE: f32 = 440.0;

        Element::column(vec![
            Element::Spread,
            Element::row(vec![
                Element::Spread,
                Element::at_most(WIDE, Element::card(self.asked())),
                Element::Spread,
            ]),
            Element::Spread,
        ])
    }

    fn commands(&self) -> Vec<Command<Message>> {
        vec![
            Command::new(Icon::Close, "Not now", Message::NotNow)
                .on(Chord::new(Modifiers::NONE, Key::Escape)),
        ]
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Heard(heard) => self.hear(heard, desk),
            Message::Typed(typed) => self.typed = typed,
            Message::Answer => self.answer(),
            Message::As(person) => self.answers_as(person),
            Message::NotNow => desk.close(),
        }
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        if !self.is_over {
            self.reply.gives_up();
        }
    }
}

fn main() -> ExitCode {
    vde_core::outcome("vde-consent", done())
}

fn done() -> Result<()> {
    if env::args().nth(1).as_deref() == Some(Leave::ASKED_BY) {
        let leave =
            Leave::heard(io::stdin().lock()).map_err(|source| Error::NotAsked { source })?;
        let says = |granted: &Granted| {
            if let Err(error) = granted.told(io::stdout().lock()) {
                eprintln!("vde-consent: nobody heard that leave was given: {error}");
            }
        };

        return Ok(vde_toolkit::run(leave::Asking::new(leave, says))?);
    }

    if env::args().nth(1).as_deref() == Some(Sharing::ASKED_BY) {
        let sharing =
            Sharing::heard(io::stdin().lock()).map_err(|source| Error::NotAsked { source })?;
        let says = |shared: &Shared| {
            if let Err(error) = shared.told(io::stdout().lock()) {
                eprintln!("vde-consent: nobody heard what is shared: {error}");
            }
        };

        return Ok(vde_toolkit::run(share::Choosing::new(sharing, says))?);
    }

    let (asks, asked) = channel();

    Consent::watched(move |consent| asks.send(consent).is_ok());

    for consent in asked {
        vde_toolkit::run(Asking::new(consent))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, Sender, channel};

    use vde_status::Heard;
    use vde_toolkit::{App, Desk};

    use super::{Asking, Message};

    fn asking() -> (Asking, Desk<Message>) {
        let (_, heard): (Sender<Heard>, Receiver<Heard>) = channel();

        (
            Asking {
                about: "Do it".to_owned(),
                action: "of.it".to_owned(),
                people: Vec::new(),
                person: 0,
                reply: vde_status::Reply::to_nobody(),
                heard: Some(heard),
                wants: None,
                typed: String::new(),
                said: String::new(),
                is_wrong: false,
                is_over: false,
            },
            Desk::default(),
        )
    }

    #[test]
    fn what_is_typed_is_given_once_and_only_when_it_is_wanted() {
        let (mut asking, mut desk) = asking();

        asking.update(Message::Typed("secret".to_owned()), &mut desk);
        asking.update(Message::Answer, &mut desk);
        assert_eq!(asking.typed, "secret");

        let wants = Heard::Wants {
            asked: "Password:".to_owned(),
            is_secret: true,
        };

        asking.update(Message::Heard(wants), &mut desk);
        asking.update(Message::Typed("secret".to_owned()), &mut desk);
        asking.update(Message::Answer, &mut desk);
        assert_eq!(asking.typed, "");
        assert_eq!(asking.wants, None);

        asking.update(Message::Heard(Heard::Wrong), &mut desk);
        assert!(asking.is_wrong);
    }
}
