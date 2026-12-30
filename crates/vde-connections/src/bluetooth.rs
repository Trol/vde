use std::rc::Rc;

use vde_core::Secret;
use vde_status::{Answer, Asking, Bluetooth, Peer, Question, Radio, Sort, Told};
use vde_toolkit::{
    Button, Element, End, Leaf, Menus, Plate, Post, SecretTyping, Setting, Sign, Tone,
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
    Typed(Secret),
    Answer(bool),
}

#[derive(Debug, Default)]
pub struct Teeth {
    radio: Option<Radio>,
    state: Option<Bluetooth>,
    joining: Option<String>,
    question: Option<Question>,
    typed: Secret,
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

    pub fn watch_as_default<M: From<Asked> + Send + 'static>(&mut self, post: &Post<M>) {
        let post = post.clone();

        self.radio = Some(Radio::watched_as_default(move |told| {
            post.send(M::from(Asked::Heard(told)))
        }));
    }

    pub const fn is_open(&self) -> bool {
        self.is_open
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
        match asked {
            Asked::Heard(Told::State(state)) => self.heard(state),

            Asked::Heard(Told::Asked(question)) => {
                self.typed.clear();
                self.question = Some(question);
            }

            Asked::Heard(Told::AskedNoMore) => {
                self.typed.clear();
                self.question = None;
            }

            Asked::Heard(Told::Failed(why)) => {
                self.failed = Some(why);
                self.joining = None;
                self.typed.clear();
                self.question = None;
            }

            Asked::Typed(text) => self.typed = text,
            Asked::Answer(is_yes) => self.answer(is_yes),

            Asked::Turn(is_on) => {
                if let Some(radio) = &self.radio {
                    radio.turn(is_on);
                }
            }

            Asked::Leave(peer) => {
                if let Some(radio) = &self.radio {
                    radio.leave(*peer);
                }
            }

            Asked::Forget(peer) => {
                if let Some(radio) = &self.radio {
                    radio.forget(*peer);
                }
            }

            Asked::Join(peer) => {
                self.failed = None;
                self.joining = Some(peer.name.clone());

                if let Some(radio) = &self.radio {
                    radio.join(*peer);
                }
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

            if self
                .question
                .as_ref()
                .is_some_and(|question| !question.asking.wants_an_answer())
            {
                self.question = None;
                self.typed.clear();
            }
        }

        let type_there_paired = self.question.as_ref().is_some_and(|question| {
            !question.asking.wants_an_answer()
                && question.device.as_deref().is_some_and(|name| {
                    self.state
                        .iter()
                        .flat_map(|state| &state.peers)
                        .any(|peer| (peer.is_known || peer.is_joined) && peer.name == name)
                })
        });

        if type_there_paired {
            self.question = None;
            self.typed.clear();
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
        if !is_yes {
            self.typed.clear();

            if let Some(question) = self.question.take() {
                question.answer(Answer::No);
            }

            return;
        }

        let Some(question) = &self.question else {
            return;
        };

        if question.asking.wants_text() {
            if !question.asking.accepts(self.typed.reveal()) {
                return;
            }

            let typed = std::mem::take(&mut self.typed);

            if let Some(question) = self.question.take() {
                question.answer(Answer::Text(typed));
            }
        } else if question.asking.wants_an_answer() {
            self.typed.clear();

            if let Some(question) = self.question.take() {
                question.answer(Answer::Yes);
            }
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
        let name = question
            .device
            .as_deref()
            .or(self.joining.as_deref())
            .unwrap_or("The other device");

        match &question.asking {
            Asking::Confirm(number) => vec![
                Element::prose(format!("Does {name} show this number too?"), Tone::Plain),
                Element::title(number),
                yes_or_no(),
            ],

            Asking::TypeThere(code) => vec![
                Element::prose(format!("Type this on {name}"), Tone::Plain),
                Element::title(code),
            ],

            Asking::Pin => self.asked_text(
                format!("Type a PIN for {name}"),
                "pin",
                "PIN",
                question.asking.accepts(self.typed.reveal()),
            ),

            Asking::Passkey => self.asked_text(
                format!("Type the number shown on {name}"),
                "passkey",
                "000000",
                question.asking.accepts(self.typed.reveal()),
            ),

            Asking::Join => vec![
                Element::prose(format!("Let {name} join this computer?"), Tone::Plain),
                yes_or_no(),
            ],

            Asking::Service(service) => vec![
                Element::prose(format!("Let {name} use {service}?"), Tone::Plain),
                yes_or_no(),
            ],
        }
    }

    fn asked_text<M: Clone + From<Asked> + 'static>(
        &self,
        prompt: String,
        key: &str,
        unless_typed: &str,
        can_be_right: bool,
    ) -> Vec<Element<M>> {
        let send = M::from(Asked::Answer(true));
        let button = Button {
            text: "Pair".to_owned(),
            icon: None,
            is_main: true,
            means: can_be_right.then(|| send.clone()),
        };

        vec![
            Element::prose(prompt, Tone::Plain),
            Element::Secret(SecretTyping {
                key: key.to_owned(),
                text: self.typed.clone(),
                unless_typed: unless_typed.to_owned(),
                icon: Some(Icon::Lock),
                takes_the_keys: true,
                is_wide: true,
                is_hidden: false,
                typed: Rc::new(|text| M::from(Asked::Typed(text))),
                entered: can_be_right.then_some(send),
            }),
            Element::row(vec![
                Element::Spread,
                Element::button("Not now", M::from(Asked::Answer(false))),
                Element::Button(button),
            ]),
        ]
    }
}

fn yes_or_no<M: Clone + From<Asked> + 'static>() -> Element<M> {
    Element::row(vec![
        Element::Spread,
        Element::button("No", M::from(Asked::Answer(false))),
        Element::main_button("Yes", M::from(Asked::Answer(true))),
    ])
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
        let menu: Menus<M> = Rc::new(move || {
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

#[cfg(test)]
mod tests {
    use vde_core::Secret;
    use vde_status::{Answer, Asking, Bluetooth, Question, Told};
    use vde_toolkit::Element;

    use super::{Asked, Teeth};

    fn on_teeth() -> Teeth {
        let mut teeth = Teeth::default();
        let mut bluetooth = Bluetooth::default();

        bluetooth.is_on = true;
        teeth.take(Asked::Heard(Told::State(Some(bluetooth))));
        teeth
    }

    fn collect_prose<M>(element: &Element<M>, out: &mut Vec<String>) {
        match element {
            Element::Prose(prose) => out.push(prose.text.clone()),
            Element::Text(text) => out.push(text.text.clone()),

            Element::Several(_, parts) => {
                for part in parts {
                    collect_prose(part, out);
                }
            }

            Element::Around(_, inner) | Element::Middle(inner) | Element::AtMost(_, inner) => {
                collect_prose(inner, out);
            }

            _ => {}
        }
    }

    fn has_typing<M>(element: &Element<M>) -> bool {
        match element {
            Element::Typing(_) | Element::Secret(_) => true,
            Element::Several(_, parts) => parts.iter().any(has_typing),

            Element::Around(_, inner) | Element::Middle(inner) | Element::AtMost(_, inner) => {
                has_typing(inner)
            }

            _ => false,
        }
    }

    fn main_button_enabled<M>(element: &Element<M>) -> Option<bool> {
        match element {
            Element::Button(button) if button.is_main => Some(button.means.is_some()),
            Element::Several(_, parts) => parts.iter().find_map(main_button_enabled),

            Element::Around(_, inner) | Element::Middle(inner) | Element::AtMost(_, inner) => {
                main_button_enabled(inner)
            }

            _ => None,
        }
    }

    #[test]
    fn debug_of_bluetooth_state_and_message_says_nothing_of_the_pin() {
        let message = Asked::Typed(Secret::of("0482"));
        let mut teeth = on_teeth();

        teeth.take(message.clone());

        for shown in [format!("{message:?}"), format!("{teeth:?}")] {
            assert!(!shown.contains("0482"));
        }
    }

    #[test]
    fn pin_and_passkey_views_check_what_is_typed_before_answering() {
        let mut teeth = on_teeth();
        let (question, heard) = Question::asked(Some("Speaker".to_owned()), Asking::Pin);

        teeth.take(Asked::Heard(Told::Asked(question)));

        let view: Element<Asked> = teeth.view();
        let mut texts = Vec::new();

        collect_prose(&view, &mut texts);

        assert!(texts.iter().any(|text| text == "Type a PIN for Speaker"));
        assert!(has_typing(&view));
        assert_eq!(main_button_enabled(&view), Some(false));

        teeth.take(Asked::Answer(true));

        assert!(heard.try_recv().is_err());

        teeth.take(Asked::Typed(Secret::of("12345678901234567")));

        assert_eq!(main_button_enabled(&teeth.view::<Asked>()), Some(false));

        teeth.take(Asked::Typed(Secret::of("0482")));

        assert_eq!(main_button_enabled(&teeth.view::<Asked>()), Some(true));

        teeth.take(Asked::Answer(true));

        assert_eq!(heard.try_recv(), Ok(Answer::Text(Secret::of("0482"))));
        assert!(teeth.question.is_none());
        assert!(teeth.typed.is_empty());

        let (question, heard) = Question::asked(Some("Keyboard".to_owned()), Asking::Passkey);

        teeth.take(Asked::Heard(Told::Asked(question)));
        teeth.take(Asked::Typed(Secret::of("1000000")));

        assert_eq!(main_button_enabled(&teeth.view::<Asked>()), Some(false));

        teeth.take(Asked::Typed(Secret::of("004215")));

        assert_eq!(main_button_enabled(&teeth.view::<Asked>()), Some(true));

        teeth.take(Asked::Answer(true));

        assert_eq!(heard.try_recv(), Ok(Answer::Text(Secret::of("004215"))));
        assert!(teeth.typed.is_empty());

        let (question, _heard) = Question::asked(Some("Speaker".to_owned()), Asking::Pin);

        teeth.take(Asked::Heard(Told::Asked(question)));
        teeth.take(Asked::Typed(Secret::of("9999")));
        teeth.take(Asked::Answer(false));

        assert!(teeth.typed.is_empty());

        let (question, _heard) = Question::asked(Some("Speaker".to_owned()), Asking::Pin);

        teeth.take(Asked::Heard(Told::Asked(question)));
        teeth.take(Asked::Typed(Secret::of("9999")));
        teeth.turned(false);

        assert!(teeth.typed.is_empty());

        let (question, _heard) = Question::asked(Some("Speaker".to_owned()), Asking::Pin);

        teeth.take(Asked::Heard(Told::Asked(question)));
        teeth.take(Asked::Typed(Secret::of("9999")));
        teeth.take(Asked::Heard(Told::Failed("Wrong".to_owned())));

        assert!(teeth.typed.is_empty());
    }

    #[test]
    fn service_and_confirm_and_type_there_name_the_device_and_closing_answers_no() {
        let mut teeth = on_teeth();
        let (question, heard) =
            Question::asked(Some("Headphones".to_owned()), Asking::Service("sound"));

        teeth.take(Asked::Heard(Told::Asked(question)));

        let view: Element<Asked> = teeth.view();
        let mut texts = Vec::new();

        collect_prose(&view, &mut texts);

        assert!(texts.iter().any(|text| text == "Let Headphones use sound?"));
        assert!(!has_typing(&view));

        teeth.turned(false);

        assert_eq!(heard.try_recv(), Ok(Answer::No));
        assert!(teeth.question.is_none());

        let (question, _heard) = Question::asked(
            Some("Phone".to_owned()),
            Asking::TypeThere("012345".to_owned()),
        );

        teeth.take(Asked::Heard(Told::Asked(question)));

        let view: Element<Asked> = teeth.view();
        let mut texts = Vec::new();

        collect_prose(&view, &mut texts);

        assert!(texts.iter().any(|text| text == "Type this on Phone"));
        assert_eq!(main_button_enabled(&view), None);

        teeth.take(Asked::Heard(Told::AskedNoMore));

        assert!(teeth.question.is_none());

        let (question, heard) = Question::asked(
            Some("Phone".to_owned()),
            Asking::Confirm("123456".to_owned()),
        );

        teeth.take(Asked::Heard(Told::Asked(question)));

        let view: Element<Asked> = teeth.view();
        let mut texts = Vec::new();

        collect_prose(&view, &mut texts);

        assert!(
            texts
                .iter()
                .any(|text| text == "Does Phone show this number too?")
        );
        assert!(texts.iter().any(|text| text == "123456"));
        assert_eq!(main_button_enabled(&view), Some(true));

        teeth.take(Asked::Answer(true));

        assert_eq!(heard.try_recv(), Ok(Answer::Yes));

        let (question, heard) = Question::asked(None, Asking::Join);

        teeth.take(Asked::Heard(Told::Asked(question)));

        let view: Element<Asked> = teeth.view();
        let mut texts = Vec::new();

        collect_prose(&view, &mut texts);

        assert!(
            texts
                .iter()
                .any(|text| text == "Let The other device join this computer?")
        );

        teeth.take(Asked::Answer(false));

        assert_eq!(heard.try_recv(), Ok(Answer::No));
    }
}
