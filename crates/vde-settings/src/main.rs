mod error;

use std::{env, path::PathBuf, process::ExitCode};

use vde_config::{
    Arranged, Buttons, Corner, Notifications, Opens, Panel, Part, Rest, Screen, Settings, Start,
    Text, Varies,
};
use vde_core::Edge;
use vde_theme::Appearance;
use vde_toolkit::{
    App, Desk, Element,
    render::Fonts,
    wayland::{ScreenHere, screens_here},
    widgets::{Asked, Book, Control, Field, Icon, Number, Pick, Said, Section},
};

use crate::error::Result;

const APPEARANCE: &str = "appearance";
const EDGE: &str = "panel.edge";
const THICKNESS: &str = "panel.thickness";
const BUTTONS: &str = "panel.buttons";
const STACKED: &str = "panel.stacked";
const PARTS: &str = "panel.parts";
const OPENS: &str = "start.opens";
const ARRANGED: &str = "start.arranged";
const KINDS: &str = "start.kinds";
const MOST_USED: &str = "start.most-used";
const WIDTH: &str = "start.width";
const HEIGHT: &str = "start.height";
const PICTURE: &str = "wallpaper.picture";
const FONT: &str = "text.font";
const FIXED_FONT: &str = "text.fixed-font";
const SIZE: &str = "text.size";
const THEME: &str = "icons.theme";
const POINTER: &str = "pointer.theme";
const POINTER_SIZE: &str = "pointer.size";
const CORNER: &str = "notifications.corner";
const AT_MOST: &str = "notifications.at-most";
const SECONDS: &str = "notifications.seconds";
const QUIET: &str = "notifications.quiet";
const DARKENS: &str = "rest.darkens-after";
const LOCKS: &str = "rest.locks";
const LAYOUT: &str = "keyboard.layout";
const VARIANT: &str = "keyboard.variant";
const OPTIONS: &str = "keyboard.options";
const SCALE: &str = "scale.";
const CORRECTED: &str = "corrected.";
const VARIES: &str = "varies.";
const HDR: &str = "hdr.";
const WHITE: &str = "white.";
const USUAL_POINTER_SIZE: u32 = 24;

const USUAL: &str = "The usual one";
const LOOKS: [(&str, Appearance); 2] = [("Dark", Appearance::Dark), ("Light", Appearance::Light)];
const EDGES: [(&str, Edge); 4] = [
    ("Bottom", Edge::Bottom),
    ("Top", Edge::Top),
    ("Left", Edge::Left),
    ("Right", Edge::Right),
];
const SHOWN: [(&str, Buttons); 2] = [("Names", Buttons::Names), ("Icons", Buttons::Icons)];
const OPENED: [(&str, Opens); 2] = [("The menu", Opens::Menu), ("The search", Opens::Search)];
const AS: [(&str, Arranged); 2] = [("Icons", Arranged::Grid), ("A list", Arranged::List)];
const PARTS_BY_NAME: [(&str, Part); 6] = [
    ("start", Part::Start),
    ("windows", Part::Windows),
    ("space", Part::Space),
    ("signs", Part::Signs),
    ("day", Part::Day),
    ("time", Part::Time),
];
const PACES: [(&str, Varies); 3] = [
    ("Filled by a window", Varies::WhenFilled),
    ("Always", Varies::Always),
    ("Never", Varies::Never),
];
const CORNERS: [(&str, Corner); 6] = [
    ("Top left", Corner::TopLeft),
    ("Top", Corner::Top),
    ("Top right", Corner::TopRight),
    ("Bottom left", Corner::BottomLeft),
    ("Bottom", Corner::Bottom),
    ("Bottom right", Corner::BottomRight),
];

#[derive(Default)]
struct Choices {
    fonts: Vec<String>,
    fixed_fonts: Vec<String>,
    icon_themes: Vec<String>,
    pointer_themes: Vec<String>,
}

struct SettingsApp {
    settings: Settings,
    choices: Choices,
    screens: Vec<Named>,
    is_kept: bool,
}

struct Named {
    name: String,
    label: &'static str,
}

#[derive(Clone, Copy, Debug)]
enum Message {}

impl SettingsApp {
    fn change(&mut self, key: &str, said: &Said) {
        let usual = Settings::default();
        let settings = &mut self.settings;
        let text = match said {
            Said::Text(text) => text.trim(),
            _ => "",
        };
        let unless_usual =
            |text: &str| (!text.is_empty() && text != USUAL).then(|| text.to_owned());
        let whole = |unless_said: u32| match said {
            Said::Number(number) => u32::try_from(*number).unwrap_or(unless_said),
            _ => unless_said,
        };

        match key {
            APPEARANCE => {
                settings.appearance = named(&LOOKS, text).unwrap_or(usual.appearance);
            }
            PICTURE => {
                settings.wallpaper.picture = (!text.is_empty()).then(|| whole_path(text));
            }
            FONT => settings.text.font = unless_usual(text),
            FIXED_FONT => settings.text.fixed_font = unless_usual(text),
            SIZE => {
                settings.text.size = match said {
                    Said::Fraction(size) => *size,
                    _ => usual.text.size,
                };
            }
            THEME => settings.icons.theme = unless_usual(text),
            POINTER => settings.pointer.theme = unless_usual(text),
            POINTER_SIZE => {
                settings.pointer.size =
                    Some(whole(USUAL_POINTER_SIZE)).filter(|size| *size != USUAL_POINTER_SIZE);
            }
            EDGE => settings.panel.edge = named(&EDGES, text).unwrap_or(usual.panel.edge),
            THICKNESS => settings.panel.thickness = whole(usual.panel.thickness),
            BUTTONS => {
                settings.panel.buttons = named(&SHOWN, text).unwrap_or(usual.panel.buttons);
            }
            STACKED => settings.panel.is_stacked = *said == Said::Yes(true),
            PARTS => {
                let parts: Vec<Part> = text
                    .split(',')
                    .filter_map(|part| named(&PARTS_BY_NAME, &part.trim().to_lowercase()))
                    .collect();

                settings.panel.parts = if parts.is_empty() {
                    usual.panel.parts
                } else {
                    parts
                };
            }
            OPENS => settings.start.opens = named(&OPENED, text).unwrap_or(usual.start.opens),
            ARRANGED => {
                settings.start.arranged = named(&AS, text).unwrap_or(usual.start.arranged);
            }
            KINDS => settings.start.shows_kinds = *said != Said::Yes(false),
            MOST_USED => settings.start.most_used = whole(usual.start.most_used),
            WIDTH => settings.start.width = whole(usual.start.width),
            HEIGHT => settings.start.height = whole(usual.start.height),
            CORNER => {
                settings.notifications.corner =
                    named(&CORNERS, text).unwrap_or(usual.notifications.corner);
            }
            AT_MOST => settings.notifications.at_most = whole(usual.notifications.at_most),
            QUIET => settings.notifications.is_quiet = *said == Said::Yes(true),
            SECONDS => settings.notifications.seconds = whole(usual.notifications.seconds),
            DARKENS => settings.rest.darkens_after = whole(usual.rest.darkens_after),
            LOCKS => settings.rest.locks = *said != Said::Yes(false),
            LAYOUT => settings.keyboard.layout = (!text.is_empty()).then(|| text.to_owned()),
            VARIANT => text.clone_into(&mut settings.keyboard.variant),
            OPTIONS => {
                settings.keyboard.options = text
                    .split(',')
                    .map(str::trim)
                    .filter(|option| !option.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
            _ => {
                if let Some(screen) = key.strip_prefix(SCALE) {
                    settings.screens.entry(screen.to_owned()).or_default().scale = match said {
                        Said::Fraction(scale) if *scale > 0.0 => Some(*scale),
                        _ => None,
                    };
                } else if let Some(screen) = key.strip_prefix(VARIES) {
                    settings
                        .screens
                        .entry(screen.to_owned())
                        .or_default()
                        .varies = named(&PACES, text).unwrap_or_default();
                } else if let Some(screen) = key.strip_prefix(CORRECTED) {
                    settings
                        .screens
                        .entry(screen.to_owned())
                        .or_default()
                        .is_corrected = *said != Said::Yes(false);
                } else if let Some(screen) = key.strip_prefix(HDR) {
                    settings
                        .screens
                        .entry(screen.to_owned())
                        .or_default()
                        .is_hdr = *said == Said::Yes(true);
                } else if let Some(screen) = key.strip_prefix(WHITE) {
                    settings
                        .screens
                        .entry(screen.to_owned())
                        .or_default()
                        .white_nits = whole(Screen::USUAL_WHITE_NITS);
                }
            }
        }
    }

    fn scale_of(&self, screen: &str) -> Option<f64> {
        self.settings.screens.get(screen)?.scale
    }

    fn of_the_look(&self) -> Vec<Field> {
        let Settings {
            appearance,
            wallpaper,
            text,
            icons,
            ..
        } = &self.settings;
        let usual = Settings::default();
        let picture = wallpaper
            .picture
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        let a_picture = |path| Control::Text(path, "~/Pictures/a.jpg");
        let a_font = |chosen: Option<&String>, options: &[String]| {
            Control::Pick(Pick {
                options: with_the_usual(options),
                chosen: chosen.map_or(USUAL, String::as_str).to_owned(),
                sought: "Look for a font",
                nothing: "No font is called that",
                heading: "Fonts",
                are_families: true,
                is_beside: false,
            })
        };
        let a_theme = |chosen: Option<&String>, options: &[String]| {
            Control::Pick(Pick {
                options: with_the_usual(options),
                chosen: chosen.map_or(USUAL, String::as_str).to_owned(),
                sought: "Look for a theme",
                nothing: "No theme is called that",
                heading: "Themes",
                are_families: false,
                is_beside: false,
            })
        };
        let Choices {
            fonts,
            fixed_fonts,
            icon_themes,
            pointer_themes,
        } = &self.choices;
        let pointer = &self.settings.pointer;
        let pointer_size = |size: u32| number(size, (16, 96), "px");

        vec![
            Field {
                group: "Colours",
                ..Field::new(
                    APPEARANCE,
                    "Appearance",
                    "Whether windows are dark or light",
                    choice(&LOOKS, *appearance),
                    &choice(&LOOKS, usual.appearance),
                )
            },
            Field {
                group: "Wallpaper",
                ..Field::new(
                    PICTURE,
                    "Picture",
                    "A picture file. Without one there are hills",
                    a_picture(picture),
                    &a_picture(String::new()),
                )
            },
            Field {
                group: "Text",
                ..Field::new(
                    FONT,
                    "Font",
                    "What everything but code is written in",
                    a_font(text.font.as_ref(), fonts),
                    &a_font(None, fonts),
                )
            },
            Field {
                group: "Text",
                ..Field::new(
                    FIXED_FONT,
                    "Font of code",
                    "One whose letters are all as wide",
                    a_font(text.fixed_font.as_ref(), fixed_fonts),
                    &a_font(None, fixed_fonts),
                )
            },
            Field {
                group: "Text",
                ..Field::new(
                    SIZE,
                    "Size",
                    "How large text is on every screen",
                    size_of_text(text.share()),
                    &size_of_text(usual.text.size),
                )
            },
            Field {
                group: "Icons",
                ..Field::new(
                    THEME,
                    "Icons",
                    "What programs and files are pictured with",
                    a_theme(icons.theme.as_ref(), icon_themes),
                    &a_theme(None, icon_themes),
                )
            },
            Field {
                group: "Pointer",
                ..Field::new(
                    POINTER,
                    "Pointer",
                    "What the pointer looks like",
                    a_theme(pointer.theme.as_ref(), pointer_themes),
                    &a_theme(None, pointer_themes),
                )
            },
            Field {
                group: "Pointer",
                ..Field::new(
                    POINTER_SIZE,
                    "Size of the pointer",
                    "How large it is",
                    pointer_size(pointer.size.unwrap_or(USUAL_POINTER_SIZE)),
                    &pointer_size(USUAL_POINTER_SIZE),
                )
            },
        ]
    }

    fn of_the_panel(&self) -> Vec<Field> {
        let panel = &self.settings.panel;
        let usual = Panel::default();
        let parts = |parts: &[Part]| {
            let names: Vec<&str> = parts
                .iter()
                .map(|part| name_of(&PARTS_BY_NAME, *part))
                .collect();

            Control::Text(names.join(", "), "start, windows, space, signs, day, time")
        };

        [
            Field {
                group: "Place",
                ..Field::new(
                    EDGE,
                    "Place",
                    "The edge of the screen the panel lies along",
                    choice(&EDGES, panel.edge),
                    &choice(&EDGES, usual.edge),
                )
            },
            Field {
                group: "Place",
                ..Field::new(
                    THICKNESS,
                    "Thickness",
                    "How much of the screen it takes",
                    thickness(panel.thick()),
                    &thickness(usual.thickness),
                )
            },
            Field {
                group: "Windows",
                ..Field::new(
                    BUTTONS,
                    "Shown by",
                    "The names of windows, or the icons of their programs alone",
                    choice(&SHOWN, panel.buttons),
                    &choice(&SHOWN, usual.buttons),
                )
            },
            Field {
                group: "Windows",
                ..Field::new(
                    STACKED,
                    "Stacked",
                    "All windows of a program behind one button",
                    Control::switch(panel.is_stacked),
                    &Control::switch(usual.is_stacked),
                )
            },
            Field {
                group: "Parts",
                ..Field::new(
                    PARTS,
                    "Parts",
                    "What it holds, in this order: start, windows, space, signs, day, time",
                    parts(&panel.parts),
                    &parts(&usual.parts),
                )
            },
        ]
        .into_iter()
        .map(|field| Field {
            section: 1,
            ..field
        })
        .collect()
    }

    fn of_the_menu(&self) -> Vec<Field> {
        let start = &self.settings.start;
        let usual = Start::default();
        let (width, height) = start.size();
        let length = |length: u32| {
            let Control::Number(number) = number(length, (Start::SMALLEST, Start::LARGEST), "px")
            else {
                return Control::switch(false);
            };

            Control::Number(Number {
                step: 20.0,
                is_said_at_the_end: true,
                ..number
            })
        };
        let most_used = |count| number(count, (0, 24), "");

        [
            Field::new(
                OPENS,
                "The Super key opens",
                "The menu of the panel, or a search in the middle of the screen",
                choice(&OPENED, start.opens),
                &choice(&OPENED, usual.opens),
            ),
            Field::new(
                ARRANGED,
                "Programs shown as",
                "Large icons side by side, or lines that say what each is",
                choice(&AS, start.arranged),
                &choice(&AS, usual.arranged),
            ),
            Field::new(
                KINDS,
                "Kinds of programs",
                "Listed beside the programs",
                Control::switch(start.shows_kinds),
                &Control::switch(usual.shows_kinds),
            ),
            Field::new(
                MOST_USED,
                "Used most",
                "How many of those used most are shown first",
                most_used(start.most_used),
                &most_used(usual.most_used),
            ),
            Field::new(
                WIDTH,
                "Width",
                "How wide the menu is",
                length(width),
                &length(usual.width),
            ),
            Field::new(
                HEIGHT,
                "Height",
                "How tall the menu is",
                length(height),
                &length(usual.height),
            ),
        ]
        .into_iter()
        .map(|field| Field {
            section: 2,
            group: "Menu",
            ..field
        })
        .collect()
    }

    fn of_notifications(&self) -> Vec<Field> {
        let notifications = &self.settings.notifications;
        let usual = Notifications::default();
        let at_most = |count: u32| number(count, (1, 20), "");
        let seconds = |count: u32| number(count, (0, 60), "s");

        [
            Field::new(
                CORNER,
                "Place",
                "Where on the screen they appear",
                choice(&CORNERS, notifications.corner),
                &choice(&CORNERS, usual.corner),
            ),
            Field::new(
                AT_MOST,
                "At once",
                "How many are shown before the others wait",
                at_most(notifications.at_most),
                &at_most(usual.at_most),
            ),
            Field::new(
                SECONDS,
                "Gone after",
                "How long one stays that says nothing of it itself",
                seconds(notifications.seconds),
                &seconds(usual.seconds),
            ),
            Field::new(
                QUIET,
                "Quiet",
                "Kept in the panel without being shown, unless it is urgent",
                Control::switch(notifications.is_quiet),
                &Control::switch(usual.is_quiet),
            ),
        ]
        .into_iter()
        .map(|field| Field {
            section: 3,
            group: "Shown",
            ..field
        })
        .collect()
    }

    fn of_the_screens(&self) -> impl Iterator<Item = Field> {
        self.screens.iter().map(|screen| Field {
            section: 4,
            group: "Size",
            ..Field::new(
                &format!("{SCALE}{}", screen.name),
                screen.label,
                "How large everything on this screen is",
                scale(self.scale_of(&screen.name)),
                &scale(None),
            )
        })
    }

    fn of_the_paces(&self) -> impl Iterator<Item = Field> {
        self.screens.iter().map(|screen| {
            let varies = self
                .settings
                .screens
                .get(&screen.name)
                .map(|screen| screen.varies)
                .unwrap_or_default();

            Field {
                section: 4,
                group: "Pace",
                ..Field::new(
                    &format!("{VARIES}{}", screen.name),
                    screen.label,
                    "When it waits for the pictures of a game, where it can",
                    choice(&PACES, varies),
                    &choice(&PACES, Varies::default()),
                )
            }
        })
    }

    fn of_the_colours(&self) -> impl Iterator<Item = Field> {
        self.screens.iter().map(|screen| {
            let is_corrected = self
                .settings
                .screens
                .get(&screen.name)
                .is_none_or(|screen| screen.is_corrected);

            Field {
                section: 4,
                group: "Colours",
                ..Field::new(
                    &format!("{CORRECTED}{}", screen.name),
                    screen.label,
                    "Colours as they are meant. Without it they are as the screen makes \
                     them, and a game that fills it is shown sooner",
                    Control::switch(is_corrected),
                    &Control::switch(true),
                )
            }
        })
    }

    fn of_the_light(&self) -> impl Iterator<Item = Field> {
        self.screens.iter().flat_map(|screen| {
            const WHITES: (u32, u32) = (80, 500);

            let wished = self.settings.screens.get(&screen.name);
            let is_hdr = wished.is_some_and(|screen| screen.is_hdr);
            let white = wished.map_or(Screen::USUAL_WHITE_NITS, |screen| screen.white_nits);
            let nits = |count| number(count, WHITES, "nits");

            let switch = Field::new(
                &format!("{HDR}{}", screen.name),
                screen.label,
                "Light far brighter than white, for films and games made for it, where \
                 the screen can",
                Control::switch(is_hdr),
                &Control::switch(false),
            );
            let brightness = is_hdr.then(|| {
                Field::new(
                    &format!("{WHITE}{}", screen.name),
                    "White",
                    "How bright a white page is while the screen shows HDR",
                    nits(white),
                    &nits(Screen::USUAL_WHITE_NITS),
                )
            });

            [Some(switch), brightness]
                .into_iter()
                .flatten()
                .map(|field| Field {
                    section: 4,
                    group: "HDR",
                    ..field
                })
        })
    }

    fn of_rest(&self) -> impl Iterator<Item = Field> {
        let Rest {
            darkens_after,
            locks,
        } = self.settings.rest;
        let usual = Rest::default();
        let minutes = |count: u32| number(count, (0, 60), "min");

        [
            Field::new(
                DARKENS,
                "Dark after",
                "How long nobody is here before the screens go dark. With 0 they stay lit",
                minutes(darkens_after),
                &minutes(usual.darkens_after),
            ),
            Field::new(
                LOCKS,
                "Locked with it",
                "The password is asked for once the screens were dark or the machine slept",
                Control::switch(locks),
                &Control::switch(usual.locks),
            ),
        ]
        .into_iter()
        .map(|field| Field {
            section: 4,
            group: "Rest",
            ..field
        })
    }

    fn of_the_keyboard(&self) -> impl Iterator<Item = Field> {
        let keyboard = &self.settings.keyboard;

        [
            (
                LAYOUT,
                "Layout",
                "Such as us, it or de, and several with commas between them",
                keyboard.layout.clone().unwrap_or_default(),
                "that of the machine",
            ),
            (
                VARIANT,
                "Variant",
                "Such as intl or nodeadkeys, one for each layout",
                keyboard.variant.clone(),
                "none",
            ),
            (
                OPTIONS,
                "Options",
                "Such as ctrl:nocaps or compose:ralt, with commas between them",
                keyboard.options.join(","),
                "none",
            ),
        ]
        .into_iter()
        .map(|(key, label, about, text, unless)| Field {
            section: 5,
            group: "Layout",
            ..Field::new(
                key,
                label,
                about,
                Control::Text(text, unless),
                &Control::Text(String::new(), unless),
            )
        })
    }
}

impl Choices {
    fn here() -> Self {
        let fonts = Fonts::default();

        Self {
            fonts: fonts.families(),
            fixed_fonts: fonts.fixed_families(),
            icon_themes: vde_programs::icon_themes(),
            pointer_themes: vde_programs::pointer_themes(),
        }
    }
}

impl Book for SettingsApp {
    fn sections(&self) -> Vec<Section> {
        [
            (
                "Appearance",
                Icon::Look,
                vec!["Colours", "Wallpaper", "Text", "Icons", "Pointer"],
            ),
            ("Panel", Icon::Window, vec!["Place", "Windows", "Parts"]),
            ("Start menu", Icon::Start, vec!["Menu"]),
            ("Notifications", Icon::Bell, vec!["Shown"]),
            (
                "Screens",
                Icon::Maximize,
                vec!["Size", "Colours", "HDR", "Pace", "Rest"],
            ),
            ("Keyboard", Icon::Keys, vec!["Layout"]),
        ]
        .into_iter()
        .map(|(name, icon, groups)| Section {
            name,
            icon,
            groups,
            head: None,
        })
        .collect()
    }

    fn fields(&self) -> Vec<Field> {
        self.of_the_look()
            .into_iter()
            .chain(self.of_the_panel())
            .chain(self.of_the_menu())
            .chain(self.of_notifications())
            .chain(self.of_the_screens())
            .chain(self.of_the_colours())
            .chain(self.of_the_light())
            .chain(self.of_the_paces())
            .chain(self.of_rest())
            .chain(self.of_the_keyboard())
            .collect()
    }
}

impl App for SettingsApp {
    type Message = Message;

    fn title(&self) -> String {
        "Settings".to_owned()
    }

    fn view(&self) -> Element<Message> {
        Element::Spread
    }

    fn update(&mut self, message: Message, _: &mut Desk<Message>) {
        match message {}
    }

    fn settled(&mut self, settings: &Settings, _: &mut Desk<Message>) {
        self.settings = settings.clone();
    }

    fn appearance(&self) -> Option<Appearance> {
        Some(self.settings.appearance)
    }

    fn book(&self) -> Option<&dyn Book> {
        Some(self)
    }

    fn book_asked(&mut self, asked: Asked, desk: &mut Desk<Message>) {
        match asked {
            Asked::Change { key, said } => {
                self.change(&key, &said);

                if key == PICTURE
                    && let Some(path) = &self.settings.wallpaper.picture
                    && !path.is_file()
                {
                    desk.say(format!("There is no file {}", path.display()));
                }

                if self.is_kept
                    && let Err(error) = self.settings.save()
                {
                    desk.say(format!("This was not saved: {error}"));
                }
            }

            Asked::Leave => desk.close(),
            Asked::Copy { .. } | Asked::Press { .. } => {}
        }
    }
}

impl Named {
    fn of(screen: ScreenHere) -> Self {
        let label = if screen.model.is_empty() {
            screen.name.clone()
        } else {
            format!("{} ({})", screen.model, screen.name)
        };

        Self {
            name: screen.name,
            label: Box::leak(label.into_boxed_str()),
        }
    }
}

fn whole_path(text: &str) -> PathBuf {
    let text = text.strip_prefix("file://").unwrap_or(text);

    match (text.strip_prefix("~/"), env::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(text),
    }
}

fn with_the_usual(options: &[String]) -> Vec<String> {
    std::iter::once(USUAL.to_owned())
        .chain(options.iter().cloned())
        .collect()
}

fn number(value: u32, (least, most): (u32, u32), unit: &'static str) -> Control {
    Control::Number(Number {
        value: value.into(),
        least: least.into(),
        most: most.into(),
        step: 1.0,
        unit,
        is_whole: true,
        is_slid: true,
        is_said_at_the_end: false,
    })
}

fn thickness(value: u32) -> Control {
    let Control::Number(number) = number(value, (Panel::THINNEST, Panel::THICKEST), "px") else {
        return Control::switch(false);
    };

    Control::Number(Number {
        step: 2.0,
        is_said_at_the_end: true,
        ..number
    })
}

const fn size_of_text(share: f64) -> Control {
    Control::Number(Number {
        value: share,
        least: Text::SMALLEST,
        most: Text::LARGEST,
        step: 0.05,
        unit: "%",
        is_whole: false,
        is_slid: true,
        is_said_at_the_end: true,
    })
}

fn name_of<T: Copy + PartialEq>(options: &[(&'static str, T)], wanted: T) -> &'static str {
    options
        .iter()
        .find(|(_, option)| *option == wanted)
        .map_or("", |(name, _)| *name)
}

fn named<T: Copy>(options: &[(&'static str, T)], name: &str) -> Option<T> {
    options
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, option)| *option)
}

fn choice<T: Copy + PartialEq>(options: &[(&'static str, T)], chosen: T) -> Control {
    Control::Choice(
        options
            .iter()
            .map(|(name, _)| (*name, Said::Text((*name).to_owned())))
            .collect(),
        options
            .iter()
            .position(|(_, option)| *option == chosen)
            .unwrap_or_default(),
    )
}

fn scale(chosen: Option<f64>) -> Control {
    const SCALES: [(&str, f64); 5] = [
        ("Fitting", 0.0),
        ("100 %", 1.0),
        ("125 %", 1.25),
        ("150 %", 1.5),
        ("200 %", 2.0),
    ];

    let away = |scale: f64| (scale - chosen.unwrap_or_default()).abs();
    let at = (0..SCALES.len())
        .min_by(|first, second| away(SCALES[*first].1).total_cmp(&away(SCALES[*second].1)))
        .unwrap_or_default();

    Control::Choice(
        SCALES
            .iter()
            .map(|(name, scale)| (*name, Said::Fraction(*scale)))
            .collect(),
        at,
    )
}

fn main() -> ExitCode {
    vde_core::outcome("vde-settings", done())
}

fn done() -> Result<()> {
    let settings = Settings::load()?;
    let screens = screens_here().map_err(vde_toolkit::Error::from)?;

    Ok(vde_toolkit::run(SettingsApp {
        settings,
        choices: Choices::here(),
        screens: screens.into_iter().map(Named::of).collect(),
        is_kept: true,
    })?)
}

#[cfg(test)]
mod tests {
    use vde_config::{Part, Settings};
    use vde_theme::Appearance;
    use vde_toolkit::{
        App, Desk,
        widgets::{Asked, Book, Said},
    };

    use super::{
        APPEARANCE, Choices, FONT, LAYOUT, Named, OPTIONS, PARTS, SECONDS, SettingsApp, USUAL,
    };

    #[test]
    fn a_change_is_worn_at_once_and_can_be_taken_back() {
        let mut app = SettingsApp {
            settings: Settings::default(),
            choices: Choices::default(),
            screens: vec![Named {
                name: "DP-1".to_owned(),
                label: "Screen",
            }],
            is_kept: false,
        };
        let mut desk = Desk::default();
        let light = app.fields()[0].control.said_by(1).unwrap();
        let change = |said| Asked::Change {
            key: APPEARANCE.to_owned(),
            said,
        };

        app.book_asked(change(light), &mut desk);

        assert_eq!(app.appearance(), Some(Appearance::Light));
        assert!(app.fields()[0].is_said);

        app.book_asked(change(Said::AsMade), &mut desk);

        assert_eq!(app.appearance(), Some(Appearance::Dark));
        assert!(!app.fields()[0].is_said);
    }

    #[test]
    fn a_panel_holds_what_is_written_and_the_usual_parts_when_none_is_known() {
        let mut app = SettingsApp {
            settings: Settings::default(),
            choices: Choices::default(),
            screens: Vec::new(),
            is_kept: false,
        };
        let text = |text: &str| Said::Text(text.to_owned());

        app.change(PARTS, &text("Time, space,windows, nonsense"));
        app.change(FONT, &text("Inter"));
        app.change(SECONDS, &Said::Number(12));

        assert_eq!(
            app.settings.panel.parts,
            [Part::Time, Part::Space, Part::Windows]
        );
        assert_eq!(app.settings.text.font.as_deref(), Some("Inter"));
        assert_eq!(app.settings.notifications.seconds, 12);

        app.change(PARTS, &text("nonsense"));
        app.change(FONT, &text(USUAL));
        app.change(SECONDS, &Said::AsMade);

        assert_eq!(app.settings, Settings::default());
    }

    #[test]
    fn a_screen_and_the_keyboard_are_set_and_taken_back() {
        let mut app = SettingsApp {
            settings: Settings::default(),
            choices: Choices::default(),
            screens: Vec::new(),
            is_kept: false,
        };
        let text = |text: &str| Said::Text(text.to_owned());

        app.change("scale.DP-1", &Said::Fraction(1.5));
        app.change(LAYOUT, &text(" us,it "));
        app.change(OPTIONS, &text("ctrl:nocaps, ,compose:ralt"));

        assert_eq!(app.scale_of("DP-1"), Some(1.5));
        assert_eq!(app.settings.keyboard.layout.as_deref(), Some("us,it"));
        assert_eq!(
            app.settings.keyboard.options,
            ["ctrl:nocaps", "compose:ralt"]
        );

        app.change("scale.DP-1", &Said::Fraction(0.0));
        app.change(LAYOUT, &Said::AsMade);
        app.change(OPTIONS, &text(""));

        assert_eq!(app.scale_of("DP-1"), None);
        assert_eq!(app.settings.keyboard, Settings::default().keyboard);
    }
}
