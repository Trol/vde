use std::{collections::HashMap, thread};

use vde_core::{Chord, Key, Modifiers, Picture, Pixels, Size};
use vde_toolkit::{
    App, Button, Cell, Command, Desk, Element, Place, Tone,
    wayland::{ToCast, picture_of},
    widgets::Icon,
};
use vde_work::{Seen, Shared, Sharing, ToShare};

const SIDE: i32 = 264;

pub struct Choosing {
    asked: Sharing,
    chosen: Vec<usize>,
    is_remembered: bool,
    pictures: HashMap<usize, Picture>,
    says: Box<dyn Fn(&Shared)>,
}

#[derive(Clone, Debug)]
pub enum Message {
    Seen(usize, Picture),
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
            says: Box::new(says),
        }
    }

    fn choose(&mut self, at: usize) {
        let was_chosen = self.chosen.contains(&at);

        if self.asked.takes_several {
            self.chosen.retain(|chosen| *chosen != at);
        } else {
            self.chosen.clear();
        }

        if !was_chosen {
            self.chosen.push(at);
        }
    }

    fn all_of(&self, seen: Seen, heading: &str) -> Vec<Element<Message>> {
        const IN_A_ROW: usize = 4;
        const WIDE: f32 = 168.0;

        let cells: Vec<_> = self
            .asked
            .all
            .iter()
            .enumerate()
            .filter(|(_, one)| one.seen == seen)
            .map(|(at, one)| {
                Element::at_most(
                    WIDE,
                    Element::Cell(Cell {
                        name: one.name.clone(),
                        icon: match seen {
                            Seen::Screen => Icon::Maximize,
                            Seen::Window => Icon::Window,
                        },
                        picture: self.pictures.get(&at).cloned(),
                        side: 132.0,
                        tone: Tone::Plain,
                        is_chosen: self.chosen.contains(&at),
                        means: Some(Message::Choose(at)),
                        menu: None,
                    }),
                )
            })
            .collect();

        if cells.is_empty() {
            return Vec::new();
        }

        [Element::toned(heading.to_owned(), Tone::Faint)]
            .into_iter()
            .chain(cells.chunks(IN_A_ROW).map(|row| Element::row(row.to_vec())))
            .collect()
    }

    fn asks(&self) -> Element<Message> {
        let mut all = self.all_of(Seen::Screen, "Screens");

        all.extend(self.all_of(Seen::Window, "Windows"));

        if all.is_empty() {
            all.push(Element::toned("There is nothing to share", Tone::Faint));
        }

        let remember = self.asked.can_be_remembered.then(|| {
            Element::switch(
                "Do not ask again",
                self.is_remembered,
                Message::Remember(!self.is_remembered),
            )
        });
        let buttons = Element::row(vec![
            Element::Spread,
            Element::button("Not now", Message::Deny),
            Element::Button(Button {
                text: "Share".to_owned(),
                icon: None,
                is_main: true,
                means: (!self.chosen.is_empty()).then_some(Message::Share),
            }),
        ]);

        Element::column(
            [
                Element::prose(self.asked.title.clone(), Tone::Plain),
                Element::column(all),
            ]
            .into_iter()
            .chain(remember)
            .chain([buttons])
            .collect(),
        )
    }
}

impl App for Choosing {
    type Message = Message;

    fn title(&self) -> String {
        "Consent".to_owned()
    }

    fn place(&self) -> Place {
        Place::Overlay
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

    fn view(&self) -> Element<Message> {
        const WIDE: f32 = 720.0;

        Element::column(vec![
            Element::Spread,
            Element::row(vec![
                Element::Spread,
                Element::at_most(WIDE, Element::card(self.asks())),
                Element::Spread,
            ]),
            Element::Spread,
        ])
    }

    fn commands(&self) -> Vec<Command<Message>> {
        vec![
            Command::new(Icon::Close, "Not now", Message::Deny)
                .on(Chord::new(Modifiers::NONE, Key::Escape)),
        ]
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Seen(at, picture) => {
                self.pictures.insert(at, picture);
            }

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

fn seen_small(one: &ToShare) -> Option<Picture> {
    let what = match one.seen {
        Seen::Screen => ToCast::Screen(one.id.clone()),
        Seen::Window => ToCast::Window(one.id.clone()),
    };

    picture_of(&what)
        .inspect_err(|error| eprintln!("vde-consent: {} is not seen: {error}", one.name))
        .ok()
        .flatten()
        .map(|pixels| Picture::from(within_a_square(&pixels)))
}

fn within_a_square(pixels: &Pixels) -> Pixels {
    const ROW: usize = SIDE as usize * Pixels::BYTES_OF_ONE;

    let Size { width, height } = pixels.size;
    let longest = width.max(height).max(1);
    let fits = |length: i32| (length * SIDE / longest).max(1);
    let small = vde_picture::scaled(
        pixels,
        Size {
            width: fits(width),
            height: fits(height),
        },
    );
    let mut square = Pixels::clear(Size {
        width: SIDE,
        height: SIDE,
    });
    let row = small.size.width as usize * Pixels::BYTES_OF_ONE;
    let left = ((SIDE - small.size.width) / 2) as usize * Pixels::BYTES_OF_ONE;
    let above = ((SIDE - small.size.height) / 2) as usize;
    let rows = square.bytes.as_chunks_mut::<ROW>().0.iter_mut().skip(above);

    for (from, to) in small.bytes.chunks_exact(row).zip(rows) {
        to[left..left + row].copy_from_slice(from);
    }

    square
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use vde_core::{Pixels, Size};
    use vde_toolkit::{App, Desk};
    use vde_work::{Seen, Shared, Sharing, ToShare};

    use super::{Choosing, Message, SIDE, within_a_square};

    fn window(id: &str) -> ToShare {
        ToShare {
            seen: Seen::Window,
            id: id.to_owned(),
            name: id.to_owned(),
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
    fn a_wide_picture_lies_in_the_middle_of_its_square() {
        let mut wide = Pixels::clear(Size {
            width: 320,
            height: 160,
        });

        wide.bytes.fill(u8::MAX);

        let square = within_a_square(&wide);
        let alpha = |x: i32, y: i32| square.bytes[((y * SIDE + x) * 4 + 3) as usize];

        assert_eq!((alpha(0, 0), alpha(0, SIDE / 2)), (0, u8::MAX));
        assert_eq!(alpha(SIDE - 1, SIDE / 2), u8::MAX);
    }
}
