use vde_connections::{
    bluetooth::{self, Teeth},
    network::{self, Air},
    sound,
};
use vde_status::{Mixer, Network, Sound};
use vde_toolkit::{Element, Post};

use crate::Message;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connection {
    Sound,
    Network,
    Bluetooth,
}

#[derive(Clone, Debug)]
pub enum Heard {
    Sound(Option<Sound>),
    Network(Option<Network>),
}

#[derive(Default)]
pub struct Connections {
    open: Option<Connection>,
    air: Air,
    teeth: Option<Teeth>,
    mixer: Option<Mixer>,
    sound: Option<Sound>,
    network: Option<Network>,
    is_network_heard: bool,
}

impl From<network::Asked> for Message {
    fn from(asked: network::Asked) -> Self {
        Self::Network(asked)
    }
}

impl From<bluetooth::Asked> for Message {
    fn from(asked: bluetooth::Asked) -> Self {
        Self::Bluetooth(asked)
    }
}

impl From<sound::Asked> for Message {
    fn from(asked: sound::Asked) -> Self {
        Self::Sound(asked)
    }
}

impl Connection {
    const FIRST: usize = 9;

    pub fn at(section: usize) -> Option<Self> {
        [Self::Sound, Self::Network, Self::Bluetooth]
            .into_iter()
            .nth(section.checked_sub(Self::FIRST)?)
    }
}

impl Connections {
    pub fn turn_to(&mut self, connection: Option<Connection>, post: &Post<Message>) {
        match self.open.take() {
            Some(Connection::Network) => self.air.end(),
            Some(Connection::Bluetooth) => {
                if let Some(teeth) = &mut self.teeth {
                    teeth.turned(false);
                }
            }
            Some(Connection::Sound) | None => {}
        }

        self.open = connection;

        match connection {
            Some(Connection::Sound) => {
                let post = post.clone();

                self.mixer.get_or_insert_with(|| {
                    Mixer::watched(move |sound| post.send(Message::Heard(Heard::Sound(sound))))
                });
            }

            Some(Connection::Network) => {
                self.air.begin(post);

                if !std::mem::replace(&mut self.is_network_heard, true) {
                    let post = post.clone();

                    Network::watched(move |network| {
                        post.send(Message::Heard(Heard::Network(network)))
                    });
                }
            }

            Some(Connection::Bluetooth) => {
                let teeth = self.teeth.get_or_insert_with(|| {
                    let mut teeth = Teeth::default();

                    teeth.watch(post);
                    teeth
                });

                teeth.turned(true);
            }

            None => {}
        }
    }

    pub fn take(&mut self, message: Message, post: &Post<Message>) {
        match message {
            Message::Network(asked) => self.air.take(asked, post),
            Message::Heard(Heard::Sound(sound)) => self.sound = sound,
            Message::Heard(Heard::Network(network)) => self.network = network,

            Message::Bluetooth(asked) => {
                if let Some(teeth) = &mut self.teeth {
                    teeth.take(asked);
                }
            }

            Message::Sound(asked) => {
                if let Some(mixer) = &self.mixer {
                    asked.of(mixer);
                }
            }

            Message::Beginning(_) | Message::Icon(_) => {}
        }
    }

    pub fn view(&self, connection: Connection) -> Option<Element<Message>> {
        Some(match connection {
            Connection::Sound => {
                let of_the_cards = self
                    .sound
                    .as_ref()
                    .map_or_else(Vec::new, |sound| sound::cards(&sound.cards));
                let whole = [sound::view(self.sound.as_ref(), |_| None)];

                Element::column(whole.into_iter().chain(of_the_cards).collect())
            }
            Connection::Network => self.air.view(self.network.as_ref()),
            Connection::Bluetooth => self.teeth.as_ref()?.view(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Connection;

    #[test]
    fn connections_come_after_what_is_set_in_the_file() {
        assert_eq!(Connection::at(8), None);
        assert_eq!(Connection::at(9), Some(Connection::Sound));
        assert_eq!(Connection::at(11), Some(Connection::Bluetooth));
        assert_eq!(Connection::at(12), None);
    }
}
