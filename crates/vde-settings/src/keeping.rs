use std::{thread, time::Duration};

use vde_config::Trial;
use vde_core::{Chord, Key, Modifiers};
use vde_toolkit::{App, Button, Command, Desk, Element, Place, Tone, widgets::Icon};

use crate::{error::Result, words};

pub const ASKED_BY: &str = "--keep-the-screens";

const SECONDS: u32 = 15;

struct Keeping {
    trial: Trial,
    left: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Message {
    Passed,
    Keep,
    TakeBack,
}

pub fn ask() -> Result<()> {
    let trial = Trial::here()?;
    let done = vde_toolkit::run(Keeping {
        trial: trial.clone(),
        left: SECONDS,
    });

    trial.take_back()?;
    Ok(done?)
}

impl Keeping {
    fn asked(&self) -> Element<Message> {
        Element::column(vec![
            Element::heading(words::screens_keep_question()),
            Element::prose(words::screens_go_back_in(self.left), Tone::Faint),
            Element::row(vec![
                Element::Spread,
                Element::button(words::go_back(), Message::TakeBack),
                Element::Button(Button {
                    text: words::keep().to_owned(),
                    icon: None,
                    is_main: true,
                    means: Some(Message::Keep),
                }),
            ]),
        ])
    }
}

impl App for Keeping {
    type Message = Message;

    fn title(&self) -> String {
        words::screens().to_owned()
    }

    fn place(&self) -> Place {
        Place::Overlay
    }

    fn begin(&mut self, desk: &mut Desk<Message>) {
        let post = desk.post();

        thread::spawn(move || {
            loop {
                thread::sleep(Duration::from_secs(1));

                if !post.send(Message::Passed) {
                    return;
                }
            }
        });
    }

    fn view(&self) -> Element<Message> {
        const WIDE: f32 = 380.0;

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
            Command::new(Icon::Undo, words::go_back(), Message::TakeBack)
                .on(Chord::new(Modifiers::NONE, Key::Escape)),
            Command::new(Icon::Check, words::keep(), Message::Keep)
                .on(Chord::new(Modifiers::NONE, Key::Enter)),
        ]
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Passed if self.left > 1 => self.left -= 1,
            Message::Passed | Message::TakeBack => desk.close(),

            Message::Keep => match self.trial.keep() {
                Ok(()) => desk.close(),
                Err(error) => desk.say(error.to_string()),
            },
        }
    }
}
