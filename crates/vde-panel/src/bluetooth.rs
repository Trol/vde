use vde_status::{Bluetooth, Peer, Question, Radio, Sort, Told};
use vde_toolkit::{
    Element, Item, Leaf, Menus, Post, Sign, Tone,
    widgets::{Entry, Icon},
};

use crate::{Message, sound::heading};

pub const NAME: &str = "bluetooth";

#[derive(Clone, Debug)]
pub enum Asked {
    Heard(Told),
    Turn(bool),
    Join(Box<Peer>),
    Leave(Box<Peer>),
    Forget(Box<Peer>),
    Answer(bool),
}

#[derive(Debug, Default)]
pub struct Teeth {
    radio: Option<Radio>,
    state: Option<Bluetooth>,
    joining: Option<String>,
    question: Option<Question>,
    failed: Option<String>,
    is_open: bool,
}

impl Teeth {
    pub fn watch(&mut self, post: &Post<Message>) {
        let post = post.clone();

        self.radio = Some(Radio::watched(move |told| {
            post.send(Message::Bluetooth(Asked::Heard(told)))
        }));
    }

    pub fn turned(&mut self, is_open: bool) {
        self.is_open = is_open;
        self.failed = None;

        if !is_open {
            self.answer(false);
        }

        self.look(is_open);
    }

    pub fn take(&mut self, asked: Asked) {
        let Some(radio) = &self.radio else {
            return;
        };

        match asked {
            Asked::Heard(Told::State(state)) => self.heard(state),
            Asked::Heard(Told::Asked(question)) => self.question = Some(question),
            Asked::Heard(Told::AskedNoMore) => self.question = None,
            Asked::Heard(Told::Failed(why)) => {
                self.failed = Some(why);
                self.joining = None;
                self.question = None;
            }

            Asked::Turn(is_on) => radio.turn(is_on),
            Asked::Leave(peer) => radio.leave(*peer),
            Asked::Forget(peer) => radio.forget(*peer),
            Asked::Answer(is_yes) => self.answer(is_yes),

            Asked::Join(peer) => {
                self.failed = None;
                self.joining = Some(peer.name.clone());
                radio.join(*peer);
            }
        }
    }

    fn heard(&mut self, state: Option<Bluetooth>) {
        let was_on = self.state.as_ref().is_some_and(|state| state.is_on);
        let is_on = state.as_ref().is_some_and(|state| state.is_on);

        self.state = state;

        if is_on && !was_on && self.is_open {
            self.look(true);
        }

        let has_joined = self.joining.as_ref().is_some_and(|name| {
            self.state
                .iter()
                .flat_map(|state| &state.peers)
                .any(|peer| peer.is_joined && peer.name == *name)
        });

        if has_joined {
            self.joining = None;
            self.question = None;
        }
    }

    fn look(&self, is_looking: bool) {
        if let Some(radio) = &self.radio
            && self.state.as_ref().is_some_and(|state| state.is_on)
        {
            radio.look(is_looking);
        }
    }

    fn answer(&mut self, is_yes: bool) {
        if let Some(question) = self.question.take() {
            question.answer(is_yes);
        }
    }

    pub fn sign(&self) -> Option<(Sign<Message>, String)> {
        let state = self.state.as_ref()?;
        let joined: Vec<&str> = state
            .peers
            .iter()
            .filter(|peer| peer.is_joined)
            .map(|peer| peer.name.as_str())
            .collect();
        let told = match (state.is_on, joined.is_empty()) {
            (false, _) => "Bluetooth is off".to_owned(),
            (true, true) => "Bluetooth".to_owned(),
            (true, false) => joined.join(", "),
        };

        Some((
            Sign {
                icon: Icon::Bluetooth,
                text: String::new(),
                tone: if joined.is_empty() {
                    Tone::Faint
                } else {
                    Tone::Plain
                },
                means: None,
                wheeled: None,
            },
            told,
        ))
    }

    pub fn leaf(&self) -> Leaf<Message> {
        const WIDE: f32 = 340.0;
        const TALLEST: f32 = 560.0;

        let mut parts = Vec::new();

        if let Some(state) = &self.state {
            parts.push(Element::switch(
                "Bluetooth",
                state.is_on,
                Message::Bluetooth(Asked::Turn(!state.is_on)),
            ));

            if let Some(why) = &self.failed {
                parts.push(Element::prose(why, Tone::Danger));
            }

            if let Some(question) = &self.question {
                parts.extend(self.asked(question));
            } else if state.is_on {
                parts.extend(self.peers(state));
            }
        } else {
            parts.push(Element::toned("There is no Bluetooth here", Tone::Faint));
        }

        Leaf {
            view: Element::column(parts),
            wide: WIDE,
            tallest: TALLEST,
        }
    }

    fn peers(&self, state: &Bluetooth) -> Vec<Element<Message>> {
        let listed = |is_known: bool| -> Vec<Element<Message>> {
            state
                .peers
                .iter()
                .filter(|peer| peer.is_known == is_known)
                .map(|peer| self.item(peer))
                .collect()
        };
        let mut parts = Vec::new();
        let (known, new) = (listed(true), listed(false));

        if !known.is_empty() {
            parts.push(heading("Yours"));
            parts.push(Element::column(known));
        }

        parts.push(heading("Others nearby"));

        if new.is_empty() {
            parts.push(Element::toned("Looking for devices", Tone::Faint));
        } else {
            parts.push(Element::column(new));
        }

        parts
    }

    fn item(&self, peer: &Peer) -> Element<Message> {
        let is_joining = self.joining.as_ref() == Some(&peer.name);
        let about = match (is_joining, peer.is_joined, peer.battery) {
            (true, ..) => "Joining".to_owned(),
            (false, true, Some(share)) => format!("{share} %"),
            (false, true, None) => "Joined".to_owned(),
            (false, false, _) => String::new(),
        };
        let means = if peer.is_joined {
            Some(Asked::Leave(Box::new(peer.clone())))
        } else {
            self.joining
                .is_none()
                .then(|| Asked::Join(Box::new(peer.clone())))
        };

        Element::Item(Item {
            icon: Some(icon_of(peer.sort)),
            picture: None,
            text: peer.name.clone(),
            tone: Tone::Plain,
            about,
            is_chosen: peer.is_joined,
            means: means.map(Message::Bluetooth),
            menu: menu_of(peer),
        })
    }

    fn asked(&self, question: &Question) -> Vec<Element<Message>> {
        let name = self.joining.as_deref().unwrap_or("The other device");
        let text = match (&question.number, question.wants_an_answer) {
            (Some(_), true) => format!("Does {name} show this number too?"),
            (Some(_), false) => format!("Type this on {name}"),
            (None, _) => format!("Let {name} join this computer?"),
        };
        let mut parts = vec![Element::prose(text, Tone::Plain)];

        if let Some(number) = &question.number {
            parts.push(Element::title(number));
        }

        if question.wants_an_answer {
            parts.push(Element::row(vec![
                Element::Spread,
                Element::button("No", Message::Bluetooth(Asked::Answer(false))),
                Element::main_button("Yes", Message::Bluetooth(Asked::Answer(true))),
            ]));
        }

        parts
    }
}

const fn icon_of(sort: Sort) -> Icon {
    match sort {
        Sort::Headphones => Icon::Loud,
        Sort::Keyboard => Icon::Keys,
        Sort::Mouse => Icon::Pointer,
        Sort::Phone => Icon::Phone,
        Sort::Other => Icon::Bluetooth,
    }
}

fn menu_of(peer: &Peer) -> Option<Menus<Message>> {
    let peer = peer.clone();

    peer.is_known.then(|| {
        let menu: Menus<Message> = std::rc::Rc::new(move || {
            let entry = |icon, text: &str, asked| Entry {
                means: Message::Bluetooth(asked),
                icon,
                text: text.to_owned(),
                about: String::new(),
                chords: Vec::new(),
                marked: None,
            };
            let first = if peer.is_joined {
                entry(Icon::Close, "Leave", Asked::Leave(Box::new(peer.clone())))
            } else {
                entry(Icon::Check, "Join", Asked::Join(Box::new(peer.clone())))
            };
            let forget = entry(Icon::Trash, "Forget", Asked::Forget(Box::new(peer.clone())));

            vec![vec![first, forget]]
        });

        menu
    })
}
