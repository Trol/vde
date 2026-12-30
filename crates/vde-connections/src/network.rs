use std::{
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use vde_core::Secret;
use vde_status::{Around, Link, Lock, Nearby, Network, NotJoined, Tunnel};
use vde_toolkit::{
    Element, End, Leaf, Menus, Plate, Post, SecretTyping, Setting, Tone,
    widgets::{Entry, Icon},
};

use crate::shared::{head, turned};

pub const NAME: &str = "network";

#[derive(Clone, Debug)]
pub enum Asked {
    Heard(Option<Around>),
    Turn(bool),
    Join(Box<Nearby>),
    Leave(Box<Nearby>),
    Forget(Box<Nearby>),
    Typed(Secret),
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
    password: Secret,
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

                self.ask_for(
                    joining.filter(|nearby| {
                        matches!(nearby.lock, Lock::Password | Lock::NewerPassword)
                    }),
                );
                self.failed = Some(why);
            }

            Asked::Ended(Ending::Failed(why)) => {
                self.password.clear();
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
        password: Option<Secret>,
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

    pub fn leaf<M: Clone + From<Asked> + 'static>(
        &self,
        network: Option<&Network>,
        settings: M,
    ) -> Leaf<M> {
        const WIDE: f32 = 350.0;
        const TALLEST: f32 = 600.0;

        let antenna = self.around.as_ref().filter(|around| around.has_an_antenna);
        let name = if antenna.is_some() {
            "Wi-Fi"
        } else {
            "Network"
        };
        let switch =
            antenna.map(|around| turned(around.is_on, M::from(Asked::Turn(!around.is_on))));

        Leaf {
            view: Element::column(vec![
                head(name, switch),
                self.found(network),
                Element::Rule,
                Element::link("Network settings", settings),
            ]),
            wide: WIDE,
            tallest: TALLEST,
        }
    }

    pub fn view<M: Clone + From<Asked> + 'static>(&self, network: Option<&Network>) -> Element<M> {
        let switch = self
            .around
            .as_ref()
            .filter(|around| around.has_an_antenna)
            .map(|around| {
                Element::Rows(vec![Element::setting(
                    "Wi-Fi",
                    "",
                    Setting::Switch {
                        is_on: around.is_on,
                        turned: M::from(Asked::Turn(!around.is_on)),
                    },
                    None,
                )])
            });

        Element::column(switch.into_iter().chain([self.found(network)]).collect())
    }

    fn found<M: Clone + From<Asked> + 'static>(&self, network: Option<&Network>) -> Element<M> {
        let Some(network) = network else {
            return Element::toned("NetworkManager is not running", Tone::Faint);
        };
        let mut parts = Vec::new();

        if network.link == Link::Wired {
            parts.push(by_cable(network));
        }

        if let Some(why) = &self.failed {
            parts.push(Element::prose(why, Tone::Danger));
        }

        if let Some(around) = &self.around {
            if let Some(nearby) = &self.asks {
                parts.extend(self.password_for(nearby));
            } else if around.is_on && around.has_an_antenna {
                parts.push(self.networks(&around.networks, network));
            }

            if !around.tunnels.is_empty() {
                let tunnels = around.tunnels.iter().map(|tunnel| {
                    let means = M::from(Asked::Turned(Box::new(tunnel.clone())));

                    Element::Plate(Plate {
                        end: End::Switch(tunnel.is_open, means),
                        ..Plate::of(Icon::Shield, &tunnel.name)
                    })
                });

                if !parts.is_empty() {
                    parts.push(Element::Parting);
                }

                parts.push(Element::column(tunnels.collect()));
            }
        }

        if parts.is_empty() {
            parts.push(Element::toned("Not connected", Tone::Faint));
        }

        Element::column(parts)
    }

    fn networks<M: Clone + From<Asked> + 'static>(
        &self,
        networks: &[Nearby],
        network: &Network,
    ) -> Element<M> {
        if networks.is_empty() {
            return Element::toned("Looking for networks", Tone::Faint);
        }

        let plate = |nearby: &Nearby| {
            let is_joining = self
                .joining
                .as_ref()
                .is_some_and(|joining| joining.name == nearby.name);
            let about = if !nearby.is_joined {
                ""
            } else if network.reaches_the_internet {
                "Connected"
            } else {
                "Connected, without the internet"
            };
            let end = match nearby.lock {
                _ if is_joining => End::Told("Connecting…".to_owned()),
                _ if nearby.is_joined => End::Icon(Icon::Check),
                Lock::Open => End::Nothing,
                Lock::Other if !nearby.is_known() => End::Told("Needs an account".to_owned()),
                _ => End::Icon(Icon::Lock),
            };
            let can_be_joined = !nearby.is_joined
                && self.joining.is_none()
                && (nearby.is_known() || nearby.lock != Lock::Other);

            Element::Plate(Plate {
                about: about.to_owned(),
                end,
                is_chosen: nearby.is_joined,
                means: can_be_joined.then(|| M::from(Asked::Join(Box::new(nearby.clone())))),
                menu: menu_of(nearby),
                ..Plate::of(icon_of(nearby.strength), &nearby.name)
            })
        };

        Element::column(networks.iter().map(plate).collect())
    }

    fn password_for<M: Clone + From<Asked> + 'static>(&self, nearby: &Nearby) -> [Element<M>; 3] {
        const SHORTEST: usize = 8;

        let can_be_right = self.password.reveal().chars().count() >= SHORTEST;
        let join = M::from(Asked::JoinWithThePassword);
        let mut button = vde_toolkit::Button {
            text: "Connect".to_owned(),
            icon: None,
            is_main: true,
            means: None,
        };

        if can_be_right {
            button.means = Some(join.clone());
        }

        [
            Element::text(format!("The password of {}", nearby.name)),
            Element::Secret(SecretTyping {
                key: "password".to_owned(),
                text: self.password.clone(),
                unless_typed: "Password".to_owned(),
                icon: Some(Icon::Lock),
                takes_the_keys: true,
                is_wide: true,
                is_hidden: true,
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

fn by_cable<M>(network: &Network) -> Element<M> {
    let about = if network.reaches_the_internet {
        "Connected by cable"
    } else {
        "By cable, without the internet"
    };

    Element::Plate(Plate {
        about: about.to_owned(),
        end: End::Icon(Icon::Check),
        is_chosen: true,
        ..Plate::of(Icon::Cable, &network.name)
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
            let leave = nearby.is_joined.then(|| {
                entry(
                    Icon::Close,
                    "Disconnect",
                    Asked::Leave(Box::new(nearby.clone())),
                )
            });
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
    use vde_core::Secret;
    use vde_toolkit::Desk;

    use super::{Air, Asked, Ending};

    #[test]
    fn debug_of_wireless_state_and_message_says_nothing_of_the_password() {
        let message = Asked::Typed(Secret::of("hunter2"));
        let mut air = Air::default();

        air.take(message.clone(), &Desk::<Asked>::default().post());

        for shown in [format!("{message:?}"), format!("{air:?}")] {
            assert!(!shown.contains("hunter2"));
            assert!(!shown.contains('7'));
        }
    }

    #[test]
    fn what_went_wrong_is_said_until_something_else_is_tried() {
        let post = Desk::<Asked>::default().post();
        let mut air = Air::default();

        air.take(Asked::Ended(Ending::Failed("It broke".to_owned())), &post);

        assert_eq!(air.failed.as_deref(), Some("It broke"));

        air.take(Asked::NotNow, &post);

        assert_eq!(air.failed, None);
    }

    #[test]
    fn a_wireless_password_is_cleared_on_submit_wrong_cancel_and_close() {
        let post = Desk::<Asked>::default().post();
        let mut air = Air::default();

        air.take(Asked::Typed(Secret::of("cancelled")), &post);
        air.take(Asked::NotNow, &post);

        assert!(air.password.is_empty());

        air.take(Asked::Typed(Secret::of("closed-leaf")), &post);
        air.end();

        assert!(air.password.is_empty());

        air.take(Asked::Typed(Secret::of("submitted")), &post);
        air.take(Asked::JoinWithThePassword, &post);
        air.take(Asked::Ended(Ending::Joined), &post);

        assert!(air.password.is_empty());

        air.take(Asked::Typed(Secret::of("turned-away")), &post);
        air.take(Asked::Ended(Ending::TurnedAway("Wrong".to_owned())), &post);

        assert!(air.password.is_empty());

        air.take(Asked::Typed(Secret::of("failed")), &post);
        air.take(Asked::Ended(Ending::Failed("No".to_owned())), &post);

        assert!(air.password.is_empty());
    }
}
