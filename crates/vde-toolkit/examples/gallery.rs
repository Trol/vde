use std::{process::ExitCode, rc::Rc};

use vde_core::{Chord, Key, Modifiers};
use vde_theme::Appearance;
use vde_toolkit::{
    App, Button, Command, Desk, Drawn, Element, Item, Setting, Tone,
    widgets::{Icon, Number, Question},
};

struct Gallery {
    name: String,
    is_on: bool,
    appearance: Appearance,
    level: f64,
    presses: usize,
}

#[derive(Clone, Debug)]
enum Message {
    Name(String),
    Turn,
    Look(Appearance),
    Level(f64),
    Greet,
    Ask,
    Forget,
}

impl App for Gallery {
    type Message = Message;

    fn title(&self) -> String {
        "Gallery".to_owned()
    }

    fn view(&self) -> Element<Message> {
        let name = match Element::typing("name", &self.name, Message::Name) {
            Element::Typing(mut typing) => {
                typing.unless_typed = "Your name".to_owned();
                typing.icon = Some(Icon::Pencil);
                typing.takes_the_keys = true;
                typing.entered = Some(Message::Greet);
                Element::Typing(typing)
            }
            element => element,
        };
        let nothing = Element::Button(Button {
            text: "Not now".to_owned(),
            icon: None,
            is_main: false,
            means: None,
        });
        let look = Element::Setting {
            name: "Appearance".to_owned(),
            about: "Said by the program here, and by the desktop unless it does".to_owned(),
            control: Setting::Choice {
                options: vec![
                    ("Dark".to_owned(), Message::Look(Appearance::Dark)),
                    ("Light".to_owned(), Message::Look(Appearance::Light)),
                ],
                chosen: Some(usize::from(self.appearance == Appearance::Light)),
            },
        };
        let level = Element::Setting {
            name: "Level".to_owned(),
            about: String::new(),
            control: Setting::Slider {
                number: Number {
                    value: self.level,
                    least: 0.0,
                    most: 1.0,
                    step: 0.01,
                    unit: "%",
                    is_whole: false,
                    is_slid: true,
                    is_said_at_the_end: false,
                },
                slid: Rc::new(Message::Level),
            },
        };
        let level_drawn = self.level as f32;
        let drawn = Element::Drawn(Drawn {
            wide: None,
            tall: 10.0,
            draw: Rc::new(move |rect, on| {
                let colour = on.wear.accent;
                let shown = vde_toolkit::widgets::Rect {
                    width: rect.width * level_drawn,
                    ..rect
                };

                on.fill(rect, on.wear.raised, rect.height / 2.0);
                on.fill(shown, colour, rect.height / 2.0);
            }),
        });
        let item = |icon, text: &str, about: &str, is_chosen| {
            Element::Item(Item {
                icon: Some(icon),
                picture: None,
                text: text.to_owned(),
                tone: Tone::Plain,
                about: about.to_owned(),
                is_chosen,
                means: Some(Message::Greet),
                menu: None,
            })
        };

        Element::column(vec![
            Element::title("Every element there is"),
            Element::prose(
                "Tab and the arrows go from one to the next, Enter and the space bar press. \
                 Ctrl+Shift+P finds a command by its name.",
                Tone::Faint,
            ),
            Element::row(vec![
                name,
                Element::main_button("Greet", Message::Greet),
                Element::button("Forget…", Message::Ask),
                nothing,
                Element::Spread,
                Element::icon(Icon::Search, Some(Message::Greet)),
                Element::toned(format!("Pressed: {}", self.presses), Tone::Accent),
            ]),
            Element::card(Element::column(vec![
                Element::switch("A switch", self.is_on, Message::Turn),
                look,
                level,
                drawn,
            ])),
            Element::heading("A list"),
            item(Icon::Folder, "A folder", "today", false),
            item(Icon::File, "A file", "yesterday", true),
            Element::Parting,
            Element::row(vec![
                Element::toned("Well", Tone::Success),
                Element::toned("Careful", Tone::Warning),
                Element::toned("Wrong", Tone::Danger),
            ]),
        ])
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Name(name) => self.name = name,
            Message::Turn => self.is_on = !self.is_on,
            Message::Look(appearance) => self.appearance = appearance,
            Message::Level(level) => self.level = level,
            Message::Forget => self.name.clear(),

            Message::Greet => {
                self.presses += 1;
                desk.say(format!("Hello {}", self.name));
            }

            Message::Ask => desk.ask(Question::new(
                "Forget the name?".to_owned(),
                self.name.clone(),
                "Forget",
                Message::Forget,
            )),
        }
    }

    fn appearance(&self) -> Option<Appearance> {
        Some(self.appearance)
    }

    fn commands(&self) -> Vec<Command<Message>> {
        vec![
            Command::new(Icon::Check, "Greet", Message::Greet)
                .on(Chord::new(Modifiers::CONTROL, Key::Letter('g'))),
            Command::new(Icon::Trash, "Forget the name", Message::Ask),
        ]
    }
}

fn main() -> ExitCode {
    vde_core::outcome(
        "gallery",
        vde_toolkit::run(Gallery {
            name: String::new(),
            is_on: true,
            appearance: Appearance::Dark,
            level: 0.4,
            presses: 0,
        }),
    )
}
