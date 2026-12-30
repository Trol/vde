use std::{
    sync::mpsc::{Receiver, TryRecvError, channel},
    thread,
};

use vde_core::Picture;
use vde_wayland::Waker;
use vde_widgets::{Icon, Size};
use vde_words::common;

use crate::{
    element::{Button, Element, Text, Tone},
    machine, words,
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const PICTURE: f32 = 48.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct About {
    pub name: &'static str,
    pub sentence: &'static str,
    pub picture: Option<Picture>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Machine {
    pub graphics: String,
    pub driver: String,
    pub kernel: String,
}

#[derive(Debug)]
pub struct Shown {
    about: About,
    machine: Option<Machine>,
    reading: Option<Receiver<Machine>>,
    is_copied: bool,
}

impl Machine {
    fn read(adapter: Option<String>, driver: Option<String>) -> Self {
        Self {
            graphics: machine::graphics(adapter.as_deref()),
            driver: driver.unwrap_or_default(),
            kernel: machine::kernel(),
        }
    }
}

impl Shown {
    pub fn opening(
        about: About,
        (adapter, driver): (Option<String>, Option<String>),
        waker: Option<Waker>,
    ) -> Self {
        let (tells, told) = channel();

        thread::spawn(move || {
            if tells.send(Machine::read(adapter, driver)).is_ok()
                && let Some(waker) = waker
            {
                waker.wake();
            }
        });

        Self {
            about,
            machine: None,
            reading: Some(told),
            is_copied: false,
        }
    }

    pub fn has_heard_of_the_machine(&mut self) -> bool {
        let Some(reading) = &self.reading else {
            return false;
        };

        match reading.try_recv() {
            Ok(machine) => self.machine = Some(machine),
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => self.machine = Some(Machine::default()),
        }

        self.reading = None;
        true
    }

    pub fn is_copied(&mut self) {
        self.is_copied = true;
    }

    fn of_this_computer(&self) -> Vec<(&'static str, String)> {
        let machine = self.machine.clone().unwrap_or_default();

        vec![
            ("Desktop", format!("VDE {VERSION}, Wayland")),
            ("Graphics", machine.graphics),
            ("Driver", machine.driver),
            ("Kernel", machine.kernel),
        ]
    }

    pub fn report(&self) -> String {
        let told = self
            .of_this_computer()
            .into_iter()
            .filter(|(_, value)| !value.is_empty())
            .map(|(name, value)| format!("{name}: {value}"));

        std::iter::once(format!("{} {VERSION}", self.about.name))
            .chain(told)
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn view<M: Clone>(&self) -> Element<M> {
        let facts = |facts: Vec<(&str, String)>| {
            Element::Facts(
                facts
                    .into_iter()
                    .map(|(name, value)| (name.to_owned(), value))
                    .collect(),
            )
        };
        let unknown = if self.machine.is_some() {
            words::unknown()
        } else {
            "…"
        };
        let named = Element::stacked(vec![
            Element::Text(Text {
                text: self.about.name.to_owned(),
                size: Size::Large,
                is_bold: true,
                tone: Tone::Plain,
            }),
            small(words::version(VERSION)),
        ]);
        let picture = self
            .about
            .picture
            .clone()
            .map(|picture| Element::Picture(picture, PICTURE));
        let (icon, text) = if self.is_copied {
            (Icon::Check, words::copied())
        } else {
            (Icon::Copy, common::copy())
        };

        let copy = Element::Copies(
            self.report(),
            Box::new(Element::Button(Button {
                text: text.to_owned(),
                icon: Some(icon),
                is_main: false,
                means: None,
            })),
        );
        let this_computer = self.of_this_computer().into_iter().map(|(name, value)| {
            let value = if value.is_empty() {
                unknown.to_owned()
            } else {
                value
            };

            (shown_name_of(name), value)
        });

        Element::close(vec![
            Element::row(picture.into_iter().chain([named]).collect()),
            Element::gap(10.0),
            Element::prose(self.about.sentence, Tone::Plain),
            Element::gap(12.0),
            facts(vec![
                (words::part_of(), "VDE".to_owned()),
                (words::licence(), words::gnu_agpl().to_owned()),
                (words::built_with(), "Rust, Vulkan, Wayland".to_owned()),
            ]),
            Element::gap(12.0),
            Element::row(vec![
                Element::stacked(vec![
                    Element::heading(words::this_computer()),
                    small(words::for_a_bug_report().to_owned()),
                ]),
                Element::Spread,
                copy,
            ]),
            Element::gap(6.0),
            facts(this_computer.collect()),
        ])
    }
}

fn shown_name_of(fact: &str) -> &str {
    match fact {
        "Desktop" => words::desktop(),
        "Graphics" => words::graphics(),
        "Driver" => words::driver(),
        "Kernel" => words::kernel(),
        other => other,
    }
}

fn small<M>(text: String) -> Element<M> {
    Element::Text(Text {
        text,
        size: Size::Small,
        tone: Tone::Faint,
        is_bold: false,
    })
}

#[cfg(test)]
mod tests {
    use super::{About, Machine, Shown, VERSION};
    use crate::element::Element;

    fn shown(machine: Option<Machine>) -> Shown {
        Shown {
            about: About {
                name: "Text Editor",
                sentence: "Reads and writes plain text and code.",
                picture: None,
            },
            machine,
            reading: None,
            is_copied: false,
        }
    }

    #[test]
    fn what_is_copied_names_the_program_and_the_computer_and_leaves_out_what_is_not_known() {
        let known = shown(Some(Machine {
            graphics: "Example GPU".to_owned(),
            driver: "Mesa 1.2.3".to_owned(),
            kernel: "Linux 6.12.0".to_owned(),
        }));
        let unknown = shown(Some(Machine::default()));

        assert_eq!(
            known.report(),
            format!(
                "Text Editor {VERSION}\nDesktop: VDE {VERSION}, Wayland\nGraphics: Example \
                 GPU\nDriver: Mesa 1.2.3\nKernel: Linux 6.12.0"
            )
        );
        assert_eq!(
            unknown.report(),
            format!("Text Editor {VERSION}\nDesktop: VDE {VERSION}, Wayland")
        );
    }

    #[test]
    fn what_is_not_known_yet_is_told_apart_from_what_cannot_be_known() {
        let facts = |shown: &Shown| {
            let mut told = Vec::new();

            shown.view::<()>().each_part(&mut |part| {
                if let Element::Facts(facts) = part {
                    told.extend(facts.clone());
                }
            });
            told
        };
        let kernel = |value: &str| ("Kernel".to_owned(), value.to_owned());

        assert!(facts(&shown(None)).contains(&kernel("…")));
        assert!(facts(&shown(Some(Machine::default()))).contains(&kernel("Unknown")));
    }
}
