use std::{
    fs::{self, File},
    path::Path,
};

use vde_config::{
    Depth, DeviceSound, Page, ProgramSound, Resampling, SeenIcon, Settings, Shows, SideBySide,
    Sound as SoundSettings, Tiles, Typing,
};
use vde_connections::{
    joining::{Field, Told},
    network::Asked,
};
use vde_core::{Picture, Pixels, Secret, Size};
use vde_picture::write_a_png;
use vde_programs::{Entry, Group, Kind};
use vde_status::{
    Address, Around, Device, Family, Jack, Link, Lock, Medium, Method, Nearby, Network, Player,
    Profile, Proxy, Radios, Saved, Shape, Sound, Sounding, Tuned, Tunnel, Values, WireGuard,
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
        sound_quality::Quality,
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

fn heard_sound() -> Sound {
    Sound {
        outputs: vec![Device {
            index: 1,
            name: "USB DAC Analog Stereo".to_owned(),
            share: 0.6,
            is_chosen: true,
            ..Device::default()
        }],
        players: vec![Player {
            index: 9,
            program: "Jukebox".to_owned(),
            share: 0.8,
            ..Player::default()
        }],
        ..Sound::default()
    }
}

fn tuned() -> Tuned {
    let shape = |depth, rate| {
        Some(Shape {
            depth: Some(depth),
            rate,
        })
    };
    let jack = |name: &str, title: &str, is_input, rate| Jack {
        name: name.to_owned(),
        title: title.to_owned(),
        is_input,
        depths: vec![Depth::Sixteen, Depth::TwentyFour, Depth::ThirtyTwo],
        rates: vec![44_100, 48_000, 88_200, 96_000],
        now: shape(Depth::ThirtyTwo, rate),
    };
    let sounding = |id, program: &str, now, played_at| Sounding {
        id,
        program: program.to_owned(),
        called: vec![program.to_owned()],
        now,
        played_at: Some(played_at),
    };

    Tuned {
        rate: 48_000,
        usual_rates: vec![48_000],
        rates: SoundSettings::RATES.into(),
        jacks: vec![
            jack("usb", "USB DAC Analog Stereo", false, 48_000),
            jack(
                "microphone",
                "Microphone with a rather long name",
                true,
                48_000,
            ),
        ],
        sounding: vec![
            sounding(1, "jukebox", shape(Depth::Sixteen, 44_100), 48_000),
            sounding(2, "Films", shape(Depth::Float, 48_000), 48_000),
        ],
    }
}

fn set_apart(settings: &mut Settings) {
    settings.sound.rates = vec![44_100, 48_000, 96_000];
    settings.sound.buffer = Some(128);
    settings.sound.resampling = Some(Resampling::Best);
    settings.sound.devices.insert(
        "usb".to_owned(),
        DeviceSound {
            bits: Some(Depth::TwentyFour),
            rate: None,
        },
    );
    settings.sound.programs.insert(
        "org.example.Jukebox".to_owned(),
        ProgramSound {
            heard_as: vec!["jukebox".to_owned()],
            rate: Some(88_200),
            resampling: None,
            buffer: Some(1024),
        },
    );
}

#[test]
#[ignore = "draws with a graphics card and is looked at by a person"]
fn the_quality_of_sound_is_drawn_in_every_look() {
    fs::create_dir_all(INTO).unwrap();

    let renderer = Renderer::open(None).unwrap();
    let jukebox = Entry {
        id: "org.example.Jukebox".to_owned(),
        name: "Jukebox".to_owned(),
        about: String::new(),
        kind: Kind::Other,
        group: Group::default(),
        icon: None,
        window: None,
        command: "jukebox".to_owned(),
        folder: None,
        needs: None,
        is_in_a_terminal: false,
        opens: Vec::new(),
        actions: Vec::new(),
    };

    for (look, appearance, language, width, text) in [
        ("dark", Appearance::Dark, Language::English, 1060, 1.0),
        ("light", Appearance::Light, Language::English, 1060, 1.0),
        ("german", Appearance::Dark, Language::German, 1060, 1.0),
        ("arabic", Appearance::Dark, Language::Arabic, 1060, 1.0),
        ("polish", Appearance::Light, Language::Polish, 1060, 1.0),
        ("narrow", Appearance::Dark, Language::German, 620, 1.0),
        ("large", Appearance::Dark, Language::German, 1060, 1.5),
    ] {
        let mut settings = Settings {
            appearance,
            language: Some(language),
            ..Settings::default()
        };

        settings.text.size = text;
        set_apart(&mut settings);
        vde_words::settle(settings.language);

        for (scene, quality) in [
            ("folded", Quality::default()),
            ("open", Quality::showing(tuned(), None)),
            (
                "program",
                Quality::showing(tuned(), Some("org.example.Jukebox")),
            ),
        ] {
            let mut app = SettingsApp {
                page: Page::Sound,
                settings: settings.clone(),
                quality,
                ..SettingsApp::default()
            };

            app.shortcuts.programs = vec![jukebox.clone()];
            app.connections.hear(Heard::Sound(Some(heard_sound())));

            let measure = Offscreen::<Drawing>::measure_of(&renderer, &settings);
            let mut window = Offscreen::of(Drawing(app), &settings, measure);

            window.is_sized(width, if scene == "folded" { 700 } else { 1900 });
            window.waits(std::time::Duration::from_secs(2));

            let pixels = window.pictured(&renderer).unwrap();
            let path = Path::new(INTO).join(format!("{look}-sound-{scene}.png"));

            write_a_png(&pixels, File::create(path).unwrap()).unwrap();
        }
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

#[test]
fn every_page_is_reached_by_keys_alone_and_nothing_on_it_is_without_words() {
    let settings = Settings::default();

    for page in Page::all() {
        let app = SettingsApp {
            page,
            settings: settings.clone(),
            ..SettingsApp::default()
        };
        let measure = vde_toolkit::widgets::Measure::like(1.0, 8.0, 17.0);
        let mut window = Offscreen::of(Drawing(app), &settings, measure);

        window.is_sized(1100, 2400);

        let walked = window.walks_by_keys();

        assert!(walked.stops > 20, "{}: {walked:#?}", page.id());
        assert_eq!(walked.nameless, Vec::<String>::new(), "{}", page.id());
        assert_eq!(walked.unreached, Vec::<String>::new(), "{}", page.id());
    }
}

#[test]
#[ignore = "draws with a graphics card and is looked at by a person"]
fn the_pages_of_windows_and_keys_are_drawn_while_windows_are_arranged() {
    fs::create_dir_all(INTO).unwrap();

    let renderer = Renderer::open(None).unwrap();

    for (look, appearance, language, tiles) in [
        ("dark", Appearance::Dark, Language::English, Tiles::Cards),
        ("light", Appearance::Light, Language::English, Tiles::NoGaps),
        ("arabic", Appearance::Dark, Language::Arabic, Tiles::Cards),
        ("german", Appearance::Dark, Language::German, Tiles::NoGaps),
        (
            "polish",
            Appearance::Light,
            Language::Polish,
            Tiles::WithNames,
        ),
    ] {
        let mut settings = Settings {
            appearance,
            language: Some(language),
            side_by_side: SideBySide::of(tiles),
            ..Settings::default()
        };

        settings.windows.are_arranged = true;
        settings.windows.typing = Typing::Follows;
        vde_words::settle(settings.language);

        for (name, page, height) in [
            ("windows", Page::Windows, 1380),
            ("shortcuts", Page::Shortcuts, 2000),
        ] {
            let app = SettingsApp {
                page,
                settings: settings.clone(),
                ..SettingsApp::default()
            };
            let measure = Offscreen::<SettingsApp>::measure_of(&renderer, &settings);
            let mut window = Offscreen::of(Drawing(app), &settings, measure);

            window.is_sized(1000, height);
            window.waits(std::time::Duration::from_secs(2));

            let pixels = window.pictured(&renderer).unwrap();
            let path = Path::new(INTO).join(format!("{look}-{name}.png"));

            write_a_png(&pixels, File::create(path).unwrap()).unwrap();
        }
    }
}
