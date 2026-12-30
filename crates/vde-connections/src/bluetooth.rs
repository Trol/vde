use vde_status::{Bluetooth, Peer, Question, Radio, Sort, Told};
use vde_toolkit::{
    Element, End, Leaf, Menus, Plate, Post, Setting, Sign, Tone,
    widgets::{Entry, Icon},
};

use crate::shared::{head, heading, turned};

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
    pub fn watch<M: From<Asked> + Send + 'static>(&mut self, post: &Post<M>) {
        let post = post.clone();

        self.radio = Some(Radio::watched(move |told| {
            post.send(M::from(Asked::Heard(told)))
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

    pub fn sign<M>(&self) -> Option<(Sign<M>, String)> {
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
                tone: if joined.is_empty() {
                    Tone::Faint
                } else {
                    Tone::Plain
                },
                ..Sign::of(Icon::Bluetooth)
            },
            told,
        ))
    }

    pub fn leaf<M: Clone + From<Asked> + 'static>(&self, settings: M) -> Leaf<M> {
        const WIDE: f32 = 350.0;
        const TALLEST: f32 = 560.0;

        let switch = self
            .state
            .as_ref()
            .map(|state| turned(state.is_on, M::from(Asked::Turn(!state.is_on))));

        Leaf {
            view: Element::column(vec![
                head("Bluetooth", switch),
                self.found(),
                Element::Rule,
                Element::link("Bluetooth settings", settings),
            ]),
            wide: WIDE,
            tallest: TALLEST,
        }
    }

    pub fn view<M: Clone + From<Asked> + 'static>(&self) -> Element<M> {
        let Some(state) = &self.state else {
            return self.found();
        };
        let switch = Element::setting(
            "Bluetooth",
            "",
            Setting::Switch {
                is_on: state.is_on,
                turned: M::from(Asked::Turn(!state.is_on)),
            },
            None,
        );

        Element::column(vec![Element::Rows(vec![switch]), self.found()])
    }

    fn found<M: Clone + From<Asked> + 'static>(&self) -> Element<M> {
        let Some(state) = &self.state else {
            return Element::toned("There is no Bluetooth here", Tone::Faint);
        };
        let failed = self
            .failed
            .as_ref()
            .map(|why| Element::prose(why, Tone::Danger));
        let rest = if let Some(question) = &self.question {
            self.asked(question)
        } else if state.is_on {
            self.peers(state)
        } else {
            vec![Element::toned("It is turned off", Tone::Faint)]
        };

        Element::column(failed.into_iter().chain(rest).collect())
    }

    fn peers<M: Clone + From<Asked> + 'static>(&self, state: &Bluetooth) -> Vec<Element<M>> {
        let listed = |is_known: bool| -> Vec<Element<M>> {
            state
                .peers
                .iter()
                .filter(|peer| peer.is_known == is_known)
                .map(|peer| self.plate(peer))
                .collect()
        };
        let mut parts = Vec::new();
        let (known, new) = (listed(true), listed(false));

        if !known.is_empty() {
            parts.push(Element::column(known));
        }

        parts.push(heading("Nearby"));
        parts.push(if new.is_empty() {
            Element::toned("Looking for devices", Tone::Faint)
        } else {
            Element::column(new)
        });
        parts
    }

    fn plate<M: Clone + From<Asked> + 'static>(&self, peer: &Peer) -> Element<M> {
        let is_joining = self.joining.as_ref() == Some(&peer.name);
        let join = || M::from(Asked::Join(Box::new(peer.clone())));
        let can_join = self.joining.is_none() && !peer.is_joined;
        let about = match (peer.is_joined, peer.battery) {
            (true, Some(share)) => format!("Connected · {share} %"),
            (true, None) => "Connected".to_owned(),
            (false, _) => String::new(),
        };

        let end = match (is_joining, peer.is_joined, peer.is_known) {
            (true, ..) => End::Told("Connecting…".to_owned()),
            (false, true, _) => End::Nothing,
            (false, false, true) => End::Told("Not connected".to_owned()),
            (false, false, false) if can_join => End::Press("Pair".to_owned(), join()),
            (false, false, false) => End::Nothing,
        };
        let means = if peer.is_joined {
            Some(M::from(Asked::Leave(Box::new(peer.clone()))))
        } else {
            can_join.then(join)
        };

        Element::Plate(Plate {
            about,
            end,
            is_chosen: peer.is_joined,
            means,
            menu: menu_of(peer),
            ..Plate::of(icon_of(peer.sort), &peer.name)
        })
    }

    fn asked<M: Clone + From<Asked> + 'static>(&self, question: &Question) -> Vec<Element<M>> {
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
                Element::button("No", M::from(Asked::Answer(false))),
                Element::main_button("Yes", M::from(Asked::Answer(true))),
            ]));
        }

        parts
    }
}

const fn icon_of(sort: Sort) -> Icon {
    match sort {
        Sort::Headphones => Icon::Headphones,
        Sort::Keyboard => Icon::Keys,
        Sort::Mouse => Icon::Mouse,
        Sort::Phone => Icon::Phone,
        Sort::Other => Icon::Bluetooth,
    }
}

fn menu_of<M: Clone + From<Asked> + 'static>(peer: &Peer) -> Option<Menus<M>> {
    let peer = peer.clone();

    peer.is_known.then(|| {
        let menu: Menus<M> = std::rc::Rc::new(move || {
            let entry = |icon, text: &str, asked| Entry {
                means: M::from(asked),
                icon,
                text: text.to_owned(),
                about: String::new(),
                chords: Vec::new(),
                marked: None,
            };
            let first = if peer.is_joined {
                entry(
                    Icon::Close,
                    "Disconnect",
                    Asked::Leave(Box::new(peer.clone())),
                )
            } else {
                entry(Icon::Check, "Connect", Asked::Join(Box::new(peer.clone())))
            };
            let forget = entry(Icon::Trash, "Forget", Asked::Forget(Box::new(peer.clone())));

            vec![vec![first, forget]]
        });

        menu
    })
}
