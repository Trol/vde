use std::{collections::HashMap, rc::Rc, thread};

use vde_core::{Chord, Key, Modifiers, Picture, Pixels, Size};
use vde_programs::Shelf;
use vde_toolkit::{
    App, Button, Command, Desk, Drawn, Element, Place, Post, Sight, Text, Tone,
    config::Settings,
    darkened,
    wayland::{ToCast, picture_of},
    widgets::{Icon, Rect, Size as Letters, Sketch},
};
use vde_words::common;
use vde_work::{Seen, Shared, Sharing, ToShare};

use crate::{dress_of, words};

pub struct Choosing {
    asked: Sharing,
    chosen: Vec<usize>,
    is_remembered: bool,
    pictures: HashMap<usize, Picture>,
    signs: HashMap<String, Picture>,
    says: Box<dyn Fn(&Shared)>,
}

#[derive(Clone, Debug)]
pub enum Message {
    Seen(usize, Picture),
    Known(HashMap<String, Picture>),
    Choose(usize),
    Remember(bool),
    Share,
    Deny,
}

impl Choosing {
    pub fn new(asked: Sharing, says: impl Fn(&Shared) + 'static) -> Self {
        let pictures = asked
            .all
            .iter()
            .enumerate()
            .filter(|(_, one)| one.seen == Seen::Screen)
            .filter_map(|(at, one)| Some((at, seen_small(one)?)))
            .collect();

        Self {
            chosen: if asked.all.len() == 1 {
                vec![0]
            } else {
                Vec::new()
            },
            asked,
            is_remembered: false,
            pictures,
            signs: HashMap::new(),
            says: Box::new(says),
        }
    }

    fn choose(&mut self, at: usize) {
        if !self.asked.takes_several {
            self.chosen = vec![at];
        } else if self.chosen.contains(&at) {
            self.chosen.retain(|chosen| *chosen != at);
        } else {
            self.chosen.push(at);
        }
    }

    fn look_for_the_signs(&self, settings: &Settings, post: Post<Message>) {
        const SIDE: u32 = 76;

        let dress = dress_of(settings);
        let programs: Vec<String> = self
            .asked
            .all
            .iter()
            .map(|one| one.program.clone())
            .chain([self.asked.program.clone()])
            .filter(|program| !program.is_empty())
            .collect();

        thread::spawn(move || {
            let entries = vde_programs::all();
            let mut shelf = Shelf::default();

            let icons = shelf.icons(&dress);
            let signs = programs
                .into_iter()
                .filter_map(|program| {
                    let icon = vde_programs::of_a_window(&entries, &program)?
                        .icon
                        .as_deref()?;

                    Some((program, icons.drawn(icon, SIDE)?))
                })
                .collect();

            post.send(Message::Known(signs));
        });
    }

    fn all_of(&self, seen: Seen, heading: &str) -> Vec<Element<Message>> {
        let (in_a_row, tall) = match seen {
            Seen::Screen => (2, 198.0),
            Seen::Window => (4, 96.0),
        };
        let mut sights: Vec<_> = self
            .asked
            .all
            .iter()
            .enumerate()
            .filter(|(_, one)| one.seen == seen)
            .map(|(at, one)| {
                Element::Sight(Sight {
                    picture: self.pictures.get(&at).cloned(),
                    tall,
                    icon: match seen {
                        Seen::Screen => Icon::Screen,
                        Seen::Window => Icon::Window,
                    },
                    sign: self.signs.get(&one.program).cloned(),
                    name: one.name.clone(),
                    about: one.about.clone(),
                    is_chosen: self.chosen.contains(&at),
                    means: Some(Message::Choose(at)),
                })
            })
            .collect();

        if sights.is_empty() {
            return Vec::new();
        }

        while !sights.len().is_multiple_of(in_a_row) {
            sights.push(nothing());
        }

        let heading = Element::Text(Text {
            text: heading.to_owned(),
            size: Letters::Small,
            tone: Tone::Faint,
            is_bold: true,
        });

        [heading]
            .into_iter()
            .chain(
                sights
                    .chunks(in_a_row)
                    .map(|row| Element::row(row.to_vec())),
            )
            .collect()
    }

    fn asks(&self) -> Element<Message> {
        const MOST: f32 = 500.0;

        let mut all = self.all_of(Seen::Screen, words::screens());

        all.extend(self.all_of(Seen::Window, words::windows()));

        if all.is_empty() {
            all.push(Element::toned(words::nothing_to_share(), Tone::Faint));
        }

        let head = Element::asked(
            Icon::Screen,
            self.signs.get(&self.asked.program).cloned(),
            self.asked.title.clone(),
            vec![words::choose_what_it_may_see().to_owned()],
        );
        let remember = self.asked.can_be_remembered.then(|| {
            Element::at_most(
                200.0,
                Element::switch(
                    words::do_not_ask_again(),
                    self.is_remembered,
                    Message::Remember(!self.is_remembered),
                ),
            )
        });
        let buttons = [
            Element::Spread,
            Element::button(common::not_now(), Message::Deny),
            Element::Button(Button {
                text: words::share().to_owned(),
                icon: None,
                is_main: true,
                means: (!self.chosen.is_empty()).then_some(Message::Share),
            }),
        ];

        Element::column(vec![
            head,
            Element::no_taller_than(MOST, "all", Element::column(all)),
            Element::row(remember.into_iter().chain(buttons).collect()),
        ])
    }
}

impl App for Choosing {
    type Message = Message;

    fn title(&self) -> String {
        words::consent().to_owned()
    }

    fn place(&self) -> Place {
        Place::Overlay
    }

    fn is_worked_by_screen_readers(&self) -> bool {
        false
    }

    fn begin(&mut self, desk: &mut Desk<Message>) {
        let windows = self
            .asked
            .all
            .iter()
            .enumerate()
            .filter(|(_, one)| one.seen == Seen::Window);

        for (at, one) in windows {
            let (one, post) = (one.clone(), desk.post());

            thread::spawn(move || {
                if let Some(picture) = seen_small(&one) {
                    post.send(Message::Seen(at, picture));
                }
            });
        }
    }

    fn settled(&mut self, settings: &Settings, desk: &mut Desk<Message>) {
        self.look_for_the_signs(settings, desk.post());
    }

    fn draw_what_is_behind(&self, whole: Rect, on: &mut Sketch<'_>) {
        darkened(whole, on);
    }

    fn view(&self) -> Element<Message> {
        const WIDE: f32 = 800.0;

        Element::column(vec![
            Element::Spread,
            Element::row(vec![
                Element::Spread,
                Element::at_most(WIDE, Element::card(Element::around(6.0, 4.0, self.asks()))),
                Element::Spread,
            ]),
            Element::Spread,
        ])
    }

    fn commands(&self) -> Vec<Command<Message>> {
        vec![
            Command::new(Icon::Close, common::not_now(), Message::Deny)
                .on(Chord::new(Modifiers::NONE, Key::Escape)),
        ]
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Seen(at, picture) => {
                self.pictures.insert(at, picture);
            }

            Message::Known(signs) => self.signs = signs,
            Message::Choose(at) => self.choose(at),
            Message::Remember(is_so) => self.is_remembered = is_so,
            Message::Deny => desk.close(),

            Message::Share => {
                (self.says)(&Shared {
                    chosen: self.chosen.clone(),
                    is_remembered: self.is_remembered,
                });
                desk.close();
            }
        }
    }
}

fn nothing() -> Element<Message> {
    Element::Drawn(Drawn {
        wide: None,
        tall: 0.0,
        draw: Rc::new(|_, _| {}),
    })
}

fn seen_small(one: &ToShare) -> Option<Picture> {
    let (what, longest) = match one.seen {
        Seen::Screen => (ToCast::Screen(one.id.clone()), 720),
        Seen::Window => (ToCast::Window(one.id.clone()), 400),
    };

    picture_of(&what)
        .inspect_err(|error| eprintln!("vde-consent: {} is not seen: {error}", one.name))
        .ok()
        .flatten()
        .map(|pixels| Picture::from(no_longer_than(pixels, longest)))
}

fn no_longer_than(pixels: Pixels, most: i32) -> Pixels {
    let Size { width, height } = pixels.size;

    let longest = width.max(height);

    if longest <= most {
        return pixels;
    }

    let fits = |length: i32| (length * most / longest).max(1);

    vde_core::scaled(
        &pixels,
        Size {
            width: fits(width),
            height: fits(height),
        },
    )
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use vde_core::{Pixels, Size};
    use vde_toolkit::{App, Desk};
    use vde_work::{Seen, Shared, Sharing, ToShare};

    use super::{Choosing, Message, no_longer_than};

    fn window(id: &str) -> ToShare {
        ToShare {
            seen: Seen::Window,
            id: id.to_owned(),
            name: id.to_owned(),
            about: String::new(),
            program: String::new(),
        }
    }

    #[test]
    fn one_is_shared_or_several_where_a_program_takes_them() {
        for (takes_several, shared) in [(false, vec![2]), (true, vec![0, 2])] {
            let (sender, said) = channel();
            let asked = Sharing {
                all: ["first", "second", "third"].map(window).to_vec(),
                takes_several,
                ..Sharing::default()
            };

            let mut choosing = Choosing::new(asked, move |shared: &Shared| {
                sender.send(shared.clone()).unwrap();
            });
            let mut desk = Desk::default();

            for at in [0, 1, 1, 2] {
                choosing.update(Message::Choose(at), &mut desk);
            }

            choosing.update(Message::Share, &mut desk);

            assert_eq!(said.try_recv().unwrap().chosen, shared);
        }
    }

    #[test]
    fn a_picture_is_made_small_and_keeps_its_shape() {
        let whole = |width, height| Pixels::clear(Size { width, height });

        assert_eq!(
            no_longer_than(whole(320, 160), 100).size,
            Size {
                width: 100,
                height: 50
            }
        );
        assert_eq!(
            no_longer_than(whole(80, 60), 100).size,
            Size {
                width: 80,
                height: 60
            }
        );
    }
}
