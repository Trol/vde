use std::{
    fs::{self, File},
    path::Path,
};

use vde_config::{Page, SeenIcon, Settings, Shows};
use vde_core::{Picture, Pixels, Size};
use vde_picture::write_a_png;
use vde_theme::Appearance;
use vde_toolkit::{Offscreen, render::Renderer};
use vde_words::Language;

use crate::{SettingsApp, pages::panel::Remembered};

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
