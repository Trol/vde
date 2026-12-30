use std::{
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use vde_status::{Around, Link, Lock, Nearby, Network, NotJoined, Tunnel};
use vde_toolkit::{
    Element, Item, Leaf, Menus, Post, Tone, Typing,
    widgets::{Entry, Icon},
};

use crate::sound::heading;

pub const NAME: &str = "network";

#[derive(Clone, Debug)]
pub enum Asked {
    Heard(Option<Around>),
    Turn(bool),
    Join(Box<Nearby>),
    Leave(Box<Nearby>),
    Forget(Box<Nearby>),
    Typed(String),
    JoinWithThePassword,
    NotNow,
    Ended(Ending),
    Turned(Box<Tunnel>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    Joined,
    TurnedAway(String),
    Failed(String),
}

#[derive(Debug, Default)]
pub struct Air {
    around: Option<Around>,
    is_open: Arc<AtomicBool>,
    asks: Option<Nearby>,
    password: String,
    joining: Option<Nearby>,
    failed: Option<String>,
}

impl Air {
    pub fn begin<M: From<Asked> + Send + 'static>(&mut self, post: &Post<M>) {
        let (is_open, post) = (Arc::new(AtomicBool::new(true)), post.clone());

        self.is_open = Arc::clone(&is_open);
        Around::watched(move |around| {
            is_open.load(Ordering::Relaxed) && post.send(M::from(Asked::Heard(around)))
        });
    }

    pub fn end(&mut self) {
        self.is_open.store(false, Ordering::Relaxed);
        self.password.clear();
        self.asks = None;
        self.failed = None;
    }

    pub fn take<M: From<Asked> + Send + 'static>(&mut self, asked: Asked, post: &Post<M>) {
        match asked {
            Asked::Heard(around) => self.around = around,
            Asked::Turn(is_on) => Around::turn(is_on),
            Asked::Leave(nearby) => nearby.leave(),
            Asked::Forget(nearby) => nearby.forget(),
            Asked::Typed(password) => self.password = password,
            Asked::Turned(tunnel) => tunnel.open_or_close(),
            Asked::NotNow => self.ask_for(None),

            Asked::Join(nearby) if nearby.is_known() || nearby.lock == Lock::Open => {
                self.join(*nearby, None, post);
            }
            Asked::Join(nearby) => self.ask_for(Some(*nearby)),

            Asked::JoinWithThePassword => {
                let password = std::mem::take(&mut self.password);

                if let Some(nearby) = self.asks.take() {
                    self.join(nearby, Some(password), post);
                }
            }

            Asked::Ended(Ending::Joined) => self.joining = None,

            Asked::Ended(Ending::TurnedAway(why)) => {
                let joining = self.joining.take();

                self.ask_for(joining.filter(|nearby| nearby.lock != Lock::Open));
                self.failed = Some(why);
            }

            Asked::Ended(Ending::Failed(why)) => {
                self.joining = None;
                self.failed = Some(why);
            }
        }
    }

    fn ask_for(&mut self, nearby: Option<Nearby>) {
        self.password.clear();
        self.failed = None;
        self.asks = nearby;
    }

    fn join<M: From<Asked> + Send + 'static>(
        &mut self,
        nearby: Nearby,
        password: Option<String>,
        post: &Post<M>,
    ) {
        let post = post.clone();

        self.ask_for(None);
        self.joining = Some(nearby.clone());
        nearby.join(password, move |done| {
            let ending = match done {
                Ok(()) => Ending::Joined,
                Err(why @ NotJoined::TurnedAway { .. }) => Ending::TurnedAway(why.to_string()),
                Err(why) => Ending::Failed(why.to_string()),
            };

            post.send(M::from(Asked::Ended(ending)));
        });
    }

    pub fn leaf<M: Clone + From<Asked> + 'static>(&self, network: Option<&Network>) -> Leaf<M> {
        const WIDE: f32 = 340.0;
        const TALLEST: f32 = 560.0;

        Leaf {
            view: Element::column(vec![heading("Network"), self.view(network)]),
            wide: WIDE,
            tallest: TALLEST,
        }
    }

    pub fn view<M: Clone + From<Asked> + 'static>(&self, network: Option<&Network>) -> Element<M> {
        let mut parts = vec![joined(network)];

        if let Some(around) = &self.around {
            if around.has_an_antenna {
                parts.push(Element::Parting);
                parts.push(Element::switch(
                    "Wi-Fi",
                    around.is_on,
                    M::from(Asked::Turn(!around.is_on)),
                ));
            }

            if let Some(why) = &self.failed {
                parts.push(Element::prose(why, Tone::Danger));
            }

            if let Some(nearby) = &self.asks {
                parts.extend(self.password_for(nearby));
            } else if around.is_on && around.has_an_antenna {
                parts.push(self.networks(&around.networks));
            }

            if !around.tunnels.is_empty() {
                parts.push(Element::Parting);
                parts.push(heading("Private networks"));
                parts.extend(around.tunnels.iter().map(|tunnel| {
                    Element::switch(
                        &tunnel.name,
                        tunnel.is_open,
                        M::from(Asked::Turned(Box::new(tunnel.clone()))),
                    )
                }));
            }
        }

        Element::column(parts)
    }

    fn networks<M: Clone + From<Asked> + 'static>(&self, networks: &[Nearby]) -> Element<M> {
        if networks.is_empty() {
            return Element::toned("Looking for networks", Tone::Faint);
        }

        Element::column(
            networks
                .iter()
                .map(|nearby| {
                    let is_joining = self
                        .joining
                        .as_ref()
                        .is_some_and(|joining| joining.name == nearby.name);
                    let about = match nearby.lock {
                        _ if is_joining => "Joining",
                        _ if nearby.is_joined => "Joined",
                        _ if nearby.is_known() => "Known",
                        Lock::Open => "Open to all",
                        Lock::Password | Lock::NewerPassword => "",
                        Lock::Other => "Needs an account",
                    };
                    let can_be_joined = !nearby.is_joined
                        && self.joining.is_none()
                        && (nearby.is_known() || nearby.lock != Lock::Other);

                    Element::Item(Item {
                        icon: Some(icon_of(nearby.strength)),
                        picture: None,
                        text: nearby.name.clone(),
                        tone: Tone::Plain,
                        about: about.to_owned(),
                        is_chosen: nearby.is_joined,
                        means: can_be_joined
                            .then(|| M::from(Asked::Join(Box::new(nearby.clone())))),
                        menu: menu_of(nearby),
                    })
                })
                .collect(),
        )
    }

    fn password_for<M: Clone + From<Asked> + 'static>(&self, nearby: &Nearby) -> [Element<M>; 3] {
        const SHORTEST: usize = 8;

        let can_be_right = self.password.chars().count() >= SHORTEST;
        let join = M::from(Asked::JoinWithThePassword);
        let mut button = vde_toolkit::Button {
            text: "Join".to_owned(),
            icon: None,
            is_main: true,
            means: None,
        };

        if can_be_right {
            button.means = Some(join.clone());
        }

        [
            Element::text(format!("The password of {}", nearby.name)),
            Element::Typing(Typing {
                key: "password".to_owned(),
                text: self.password.clone(),
                unless_typed: "Password".to_owned(),
                icon: Some(Icon::Lock),
                takes_the_keys: true,
                is_wide: true,
                is_secret: true,
                selects: None,
                typed: Rc::new(|password| M::from(Asked::Typed(password))),
                entered: can_be_right.then_some(join),
            }),
            Element::row(vec![
                Element::Spread,
                Element::button("Not now", M::from(Asked::NotNow)),
                Element::Button(button),
            ]),
        ]
    }
}

pub const fn icon_of(strength: u8) -> Icon {
    match strength {
        0..=33 => Icon::Faint,
        34..=66 => Icon::Fair,
        _ => Icon::Strong,
    }
}

fn joined<M>(network: Option<&Network>) -> Element<M> {
    let Some(network) = network else {
        return Element::toned("NetworkManager is not running", Tone::Faint);
    };

    let (icon, about) = match network.link {
        Link::Cut => return Element::toned("Not joined to any", Tone::Faint),
        Link::Joining => (Icon::Cut, "Joining"),
        Link::Wired | Link::Wireless { .. } if !network.reaches_the_internet => {
            (Icon::Cut, "No internet")
        }
        Link::Wired => (Icon::Cable, "By cable"),
        Link::Wireless { strength } => (icon_of(strength), "By Wi-Fi"),
    };

    Element::Item(Item {
        icon: Some(icon),
        picture: None,
        text: network.name.clone(),
        tone: Tone::Plain,
        about: about.to_owned(),
        is_chosen: false,
        means: None,
        menu: None,
    })
}

fn menu_of<M: Clone + From<Asked> + 'static>(nearby: &Nearby) -> Option<Menus<M>> {
    let nearby = nearby.clone();

    nearby.is_known().then(|| {
        let menu: Menus<M> = Rc::new(move || {
            let entry = |icon, text: &str, asked| Entry {
                means: M::from(asked),
                icon,
                text: text.to_owned(),
                about: String::new(),
                chords: Vec::new(),
                marked: None,
            };
            let leave = nearby
                .is_joined
                .then(|| entry(Icon::Close, "Leave", Asked::Leave(Box::new(nearby.clone()))));
            let forget = entry(
                Icon::Trash,
                "Forget",
                Asked::Forget(Box::new(nearby.clone())),
            );

            vec![leave.into_iter().chain([forget]).collect()]
        });

        menu
    })
}

#[cfg(test)]
mod tests {
    use vde_toolkit::Desk;

    use super::{Air, Asked, Ending};

    #[test]
    fn what_went_wrong_is_said_until_something_else_is_tried() {
        let post = Desk::<Asked>::default().post();
        let mut air = Air::default();

        air.take(Asked::Ended(Ending::Failed("It broke".to_owned())), &post);
        assert_eq!(air.failed.as_deref(), Some("It broke"));

        air.take(Asked::NotNow, &post);
        assert_eq!(air.failed, None);
    }
}
