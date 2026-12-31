use std::{
    fs::{self, File},
    path::Path,
};

use vde_config::{Page, SeenIcon, Settings, Shows};
use vde_connections::{
    joining::{Field, Told},
    network::Asked,
};
use vde_core::{Picture, Pixels, Secret, Size};
use vde_picture::write_a_png;
use vde_status::{
    Address, Around, Family, Link, Lock, Medium, Method, Nearby, Network, Profile, Proxy, Radios,
    Saved, Tunnel, Values, WireGuard,
};
use vde_theme::{Appearance, Theme};
use vde_toolkit::{App, Desk, Dialog, Element, Offscreen, render::Renderer};
use vde_words::Language;

use crate::{
    Message, SettingsApp,
    pages::{
        connections::Heard,
        networks::{self, Networks, VpnLine},
        panel::Remembered,
    },
};

const INTO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/h/pictures");

fn square([red, green, blue]: [u8; 3]) -> Picture {
    const SIDE: i32 = 48;
    const CUT: i32 = 10;

    let bytes = (0..SIDE)
        .flat_map(|y| (0..SIDE).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let is_inside = x.min(SIDE - 1 - x) + y.min(SIDE - 1 - y) >= CUT;

            if is_inside {
                [blue, green, red, 255]
            } else {
                [0; 4]
            }
        })
        .collect();

    Picture::from(Pixels {
        size: Size {
            width: SIDE,
            height: SIDE,
        },
        bytes,
    })
}

fn remembered() -> Vec<Remembered> {
    [
        ("chat", "Parley", [0x5b, 0x8d, 0xd9]),
        ("sync", "Cloud folder", [0x4c, 0xa8, 0x73]),
        (
            "music",
            "Jukebox with a very long name that goes on and on and on",
            [0xd9, 0x7a, 0x4a],
        ),
    ]
    .map(|(id, name, colour)| Remembered {
        seen: SeenIcon {
            id: id.to_owned(),
            name: name.to_owned(),
        },
        picture: Some(square(colour)),
    })
    .into()
}

#[test]
#[ignore = "draws with a graphics card and is looked at by a person"]
fn the_page_of_the_taskbar_is_drawn_in_every_look() {
    fs::create_dir_all(INTO).unwrap();

    let renderer = Renderer::open(None).unwrap();

    for (name, appearance, language) in [
        ("dark", Appearance::Dark, Language::English),
        ("light", Appearance::Light, Language::English),
        ("arabic", Appearance::Dark, Language::Arabic),
        ("german", Appearance::Dark, Language::German),
    ] {
        let mut settings = Settings {
            appearance,
            language: Some(language),
            ..Settings::default()
        };

        settings.panel.show("sync", Shows::BehindTheArrow);
        settings.panel.show("vde:bluetooth", Shows::Never);
        vde_words::settle(settings.language);

        let app = SettingsApp {
            page: Page::Panel,
            settings: settings.clone(),
            remembered: remembered(),
            ..SettingsApp::default()
        };
        let measure = Offscreen::<SettingsApp>::measure_of(&renderer, &settings);
        let mut window = Offscreen::of(app, &settings, measure);

        window.is_sized(1060, 1800);

        let pixels = window.pictured(&renderer).unwrap();
        let path = Path::new(INTO).join(format!("{name}-settings.png"));

        write_a_png(&pixels, File::create(path).unwrap()).unwrap();
    }
}

fn around() -> Around {
    Around {
        has_an_antenna: true,
        is_on: true,
        networks: vec![
            Nearby::unknown("Maple Street", 88, Lock::Password),
            Nearby::unknown("eduroam", 71, Lock::Account),
            Nearby::unknown(
                "Guest of the café on the corner with a long name",
                44,
                Lock::Open,
            ),
            Nearby::unknown("Old printer", 20, Lock::Other),
        ],
        tunnels: vec![Tunnel::unknown("Office"), Tunnel::unknown("Home server")],
        saved: vec![
            Saved::unknown("Maple Street", Medium::Wireless, true),
            Saved::unknown("Wired connection 1", Medium::Wired, false),
            Saved::unknown("Station", Medium::Wireless, false),
        ],
    }
}

fn profile() -> Profile {
    Profile {
        saved: Saved::unknown("Maple Street", Medium::Wireless, true),
        values: Values {
            joins_by_itself: true,
            proxy: Proxy::Pac("http://proxy.example/wpad.dat".to_owned()),
            v4: Family {
                method: Method::Fixed,
                address: Address::read("192.168.1.40/24"),
                gateway: "192.168.1.1".parse().ok(),
                more_addresses: 1,
            },
            dns: vec!["9.9.9.9".to_owned(), "2620:fe::fe".to_owned()],
            ..Values::default()
        },
    }
}

fn wireguard() -> WireGuard {
    let text = "[Interface]\n\
                PrivateKey = dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqsXf7pR25LCo=\n\
                Address = 10.8.0.2/32\nDNS = 10.8.0.1, corp.example\nPostUp = iptables -A x\n\
                [Peer]\nPublicKey = 3p7bfXt9wbTTW2HC7OQ1Nz+DQ8hbeGdNrfx+FG+IK08=\n\
                AllowedIPs = 0.0.0.0/0, ::/0\nEndpoint = vpn.example.com:51820\n";

    WireGuard::parsed("Office", text).unwrap()
}

fn typed(field: Field, text: &str) -> Message {
    Message::Network(Asked::Told(Told::Typed(field, text.to_owned())))
}

fn a_vpn_line(line: VpnLine, text: &str) -> Message {
    Message::Networks(networks::Asked::TypedVpn(line, text.to_owned()))
}

struct Drawing(SettingsApp);

impl App for Drawing {
    type Message = Message;

    fn title(&self) -> String {
        self.0.title()
    }

    fn appearance(&self) -> Option<Appearance> {
        self.0.appearance()
    }

    fn view(&self) -> Element<Message> {
        self.0.view()
    }

    fn theme(&self, desktop: Theme) -> Theme {
        self.0.theme(desktop)
    }

    fn dialog(&self) -> Option<Dialog<Message>> {
        self.0.dialog()
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        self.0.update(message, desk);
    }
}

type Scene = (&'static str, fn() -> Vec<Message>, Option<fn() -> Networks>);

fn scenes() -> Vec<Scene> {
    vec![
        ("page", Vec::new, None),
        (
            "hidden",
            || {
                vec![
                    Message::Network(Asked::JoinHidden),
                    typed(Field::Name, "Cellar"),
                    Message::Network(Asked::Told(Told::Password(Secret::of("a password")))),
                ]
            },
            None,
        ),
        (
            "account",
            || {
                vec![
                    Message::Network(Asked::Join(Box::new(Nearby::unknown(
                        "eduroam",
                        71,
                        Lock::Account,
                    )))),
                    typed(Field::Identity, "a.person@example.edu"),
                    Message::Network(Asked::Told(Told::ShowMore(true))),
                ]
            },
            None,
        ),
        (
            "account-unchecked",
            || {
                vec![
                    Message::Network(Asked::Join(Box::new(Nearby::unknown(
                        "eduroam",
                        71,
                        Lock::Account,
                    )))),
                    typed(Field::Identity, "person"),
                    Message::Network(Asked::Told(Told::ShowMore(true))),
                    Message::Network(Asked::Told(Told::Unchecked(true))),
                ]
            },
            None,
        ),
        (
            "saved",
            Vec::new,
            Some(|| Networks::showing(profile(), true)),
        ),
        (
            "saved-wrong",
            || {
                vec![
                    Message::Networks(networks::Asked::Typed(
                        networks::Line::Prefix(networks::Of::V4),
                        "40".to_owned(),
                    )),
                    Message::Networks(networks::Asked::Typed(
                        networks::Line::Dns,
                        "9.9.9.9, quad".to_owned(),
                    )),
                ]
            },
            Some(|| Networks::showing(profile(), false)),
        ),
        (
            "vpn-file",
            || {
                vec![Message::Networks(networks::Asked::ReadVpn(Box::new(Ok(
                    wireguard(),
                ))))]
            },
            None,
        ),
        (
            "vpn-by-hand",
            || {
                vec![
                    Message::Networks(networks::Asked::AddByHand),
                    a_vpn_line(VpnLine::Name, "Office"),
                    Message::Networks(networks::Asked::MakeAKey),
                    a_vpn_line(VpnLine::Addresses, "10.0.0.2/32"),
                    a_vpn_line(VpnLine::Endpoint, "vpn.example.com"),
                ]
            },
            None,
        ),
    ]
}

#[test]
#[ignore = "draws with a graphics card and is looked at by a person"]
fn the_page_of_the_network_is_drawn_in_every_look() {
    fs::create_dir_all(INTO).unwrap();

    let renderer = Renderer::open(None).unwrap();

    for (look, appearance, language, width) in [
        ("dark", Appearance::Dark, Language::English, 1060),
        ("light", Appearance::Light, Language::English, 1060),
        ("german", Appearance::Dark, Language::German, 1060),
        ("arabic", Appearance::Dark, Language::Arabic, 1060),
        ("narrow", Appearance::Dark, Language::German, 620),
    ] {
        let settings = Settings {
            appearance,
            language: Some(language),
            ..Settings::default()
        };

        vde_words::settle(settings.language);

        for (scene, messages, networks) in scenes() {
            let app = SettingsApp {
                page: Page::Network,
                settings: settings.clone(),
                networks: networks.map(|made| made()).unwrap_or_default(),
                ..SettingsApp::default()
            };
            let measure = Offscreen::<Drawing>::measure_of(&renderer, &settings);
            let mut window = Offscreen::of(Drawing(app), &settings, measure);
            let is_tall = scene.starts_with("vpn");

            window.is_sized(width, if is_tall { 900 } else { 1500 });
            window.says(Message::Heard(Heard::Network(Some(Network {
                link: Link::Wireless { strength: 88 },
                name: "Maple Street".to_owned(),
                reaches_the_internet: true,
                radios: Radios {
                    wifi: Some(true),
                    broadband: None,
                },
            }))));
            window.says(Message::Network(Asked::Heard(Some(around()))));

            for message in messages() {
                window.says(message);
            }

            window.waits(std::time::Duration::from_secs(2));

            let pixels = window.pictured(&renderer).unwrap();
            let path = Path::new(INTO).join(format!("{look}-network-{scene}.png"));

            write_a_png(&pixels, File::create(path).unwrap()).unwrap();
        }
    }
}
