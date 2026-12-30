mod beginning;
mod connections;
mod error;
mod keeping;
mod keys;
mod pointing;
mod screens;

use std::{
    collections::BTreeMap,
    env,
    path::PathBuf,
    process::{Child, Command, ExitCode},
    thread,
};

use vde_config::{
    Arranged, Buttons, Clipboard, Corner, Desks, Hours, Keyboard, Notifications, Opens, Panel,
    Part, Rest, Screen, Settings, Start, Text, TitleBars, Trial,
};
use vde_connections::{bluetooth, network, sound};
use vde_core::{Edge, Picture};
use vde_theme::Appearance;
use vde_toolkit::{
    App, Desk, Element,
    render::Fonts,
    wayland::screens_here,
    widgets::{Asked, Book, Control, Field, Icon, Number, Pick, Said, Section},
};

use crate::{
    beginning::Beginning,
    connections::{Connection, Connections, Heard},
    error::Result,
    screens::Named,
};

const APPEARANCE: &str = "appearance";
const TITLE_BARS: &str = "windows.title-bars";
const BAR_ICONS: &str = "windows.icons";
const EDGE: &str = "panel.edge";
const ON: &str = "panel.screen";
const EVERYWHERE: &str = "panel.everywhere";
const ITS_WINDOWS: &str = "panel.own-windows";
const HOURS: &str = "time.hours";
const THICKNESS: &str = "panel.thickness";
const BUTTONS: &str = "panel.buttons";
const STACKED: &str = "panel.stacked";
const PARTS: &str = "panel.parts";
const DESKS: &str = "desktops.count";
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
const FOLDERS: &str = "icons.folders";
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
const REPEATS_AFTER: &str = "keyboard.repeats-after";
const REPEATS_A_SECOND: &str = "keyboard.repeats-a-second";
const NUMBERS: &str = "keyboard.numbers";
const KEEPS: &str = "clipboard.keeps";
const USUAL_POINTER_SIZE: u32 = 24;

const USUAL: &str = "The usual one";
const AS_THE_PACK: &str = "As the icons have them";
const FOLDER_COLOURS: [&str; 16] = [
    "Violet",
    "Indigo",
    "Blue",
    "Cyan",
    "Teal",
    "Green",
    "Yellow",
    "Orange",
    "Deeporange",
    "Red",
    "Pink",
    "Magenta",
    "Brown",
    "Grey",
    "Bluegrey",
    "Black",
];
const LOOKS: [(&str, Appearance); 2] = [("Dark", Appearance::Dark), ("Light", Appearance::Light)];
const THICK: [(&str, TitleBars); 3] = [
    ("Small", TitleBars::Small),
    ("Usual", TitleBars::Usual),
    ("Large", TitleBars::Large),
];
const EDGES: [(&str, Edge); 4] = [
    ("Bottom", Edge::Bottom),
    ("Top", Edge::Top),
    ("Left", Edge::Left),
    ("Right", Edge::Right),
];
const THE_FIRST: &str = "The first one";
const COUNTED: [(&str, Hours); 3] = [
    ("As the language", Hours::Language),
    ("To twelve", Hours::Twelve),
    ("To twenty-four", Hours::TwentyFour),
];
const SHOWN: [(&str, Buttons); 2] = [("Names", Buttons::Names), ("Icons", Buttons::Icons)];
const OPENED: [(&str, Opens); 2] = [("The menu", Opens::Menu), ("The search", Opens::Search)];
const AS: [(&str, Arranged); 2] = [("Icons", Arranged::Grid), ("A list", Arranged::List)];
const PARTS_BY_NAME: [(&str, Part); 7] = [
    ("start", Part::Start),
    ("desktops", Part::Desks),
    ("windows", Part::Windows),
    ("space", Part::Space),
    ("signs", Part::Signs),
    ("day", Part::Day),
    ("time", Part::Time),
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
    beginning: Beginning,
    connections: Connections,
    settings: Settings,
    choices: Choices,
    screens: Vec<Named>,
    is_kept: bool,
    icon: Option<Picture>,
    keeping: Option<Child>,
}

#[derive(Clone, Debug)]
enum Message {
    Network(network::Asked),
    Bluetooth(bluetooth::Asked),
    Sound(sound::Asked),
    Heard(Heard),
    Beginning(beginning::Asked),
    Icon(Option<Picture>),
}

impl SettingsApp {
    fn keep(&mut self, before: &BTreeMap<String, Screen>) -> vde_config::Result<()> {
        let usual = Screen::default();
        let may_not_be_seen =
            self.settings.screens.iter().any(|(name, screen)| {
                screen.may_not_be_seen_as(before.get(name).unwrap_or(&usual))
            });

        if !may_not_be_seen {
            return self.settings.save();
        }

        let trial = Trial::here()?;

        trial.begin(before)?;
        self.settings.save()?;

        if let Some(mut asking) = self.keeping.take() {
            let _ = asking.kill();
            let _ = asking.wait();
        }

        let asking =
            env::current_exe().and_then(|own| Command::new(own).arg(keeping::ASKED_BY).spawn());

        match asking {
            Ok(asking) => {
                self.keeping = Some(asking);
                Ok(())
            }

            Err(error) => {
                eprintln!("vde-settings: nobody asks about the screens: {error}");
                trial.take_back()
            }
        }
    }

    fn look_for_the_icon(&self, desk: &Desk<Message>) {
        const NAME: &str = "preferences-system";
        const SIDE: u32 = 64;

        let post = desk.post();
        let theme = self.settings.icons.theme.clone();
        let is_on_dark = self.settings.appearance == Appearance::Dark;

        thread::spawn(move || {
            post.send(Message::Icon(vde_programs::icon_of(
                NAME,
                theme.as_deref(),
                is_on_dark,
                SIDE,
            )))
        });
    }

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
            FOLDERS => {
                settings.icons.folders = if text == AS_THE_PACK {
                    String::new()
                } else if text.is_empty() {
                    usual.icons.folders
                } else {
                    text.to_lowercase()
                };
            }
            POINTER => settings.pointer.theme = unless_usual(text),
            POINTER_SIZE => {
                settings.pointer.size =
                    Some(whole(USUAL_POINTER_SIZE)).filter(|size| *size != USUAL_POINTER_SIZE);
            }
            TITLE_BARS => {
                settings.windows.title_bars =
                    named(&THICK, text).unwrap_or(usual.windows.title_bars);
            }
            BAR_ICONS => settings.windows.shows_icons = *said != Said::Yes(false),
            EDGE => settings.panel.edge = named(&EDGES, text).unwrap_or(usual.panel.edge),
            ON => {
                settings.panel.screen = unless_usual(text).filter(|screen| screen != THE_FIRST);
            }
            HOURS => settings.time.hours = named(&COUNTED, text).unwrap_or(usual.time.hours),
            THICKNESS => settings.panel.thickness = whole(usual.panel.thickness),
            BUTTONS => {
                settings.panel.buttons = named(&SHOWN, text).unwrap_or(usual.panel.buttons);
            }
            EVERYWHERE => settings.panel.is_everywhere = *said == Said::Yes(true),
            ITS_WINDOWS => {
                settings.panel.shows_only_its_windows = *said == Said::Yes(true);
            }
            DESKS => settings.desks.count = whole(usual.desks.count),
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
            REPEATS_AFTER => settings.keyboard.repeats_after = whole(usual.keyboard.repeats_after),
            REPEATS_A_SECOND => {
                settings.keyboard.repeats_a_second = whole(usual.keyboard.repeats_a_second);
            }
            NUMBERS => settings.keyboard.locks_numbers = *said == Said::Yes(true),
            KEEPS => settings.clipboard.keeps = whole(usual.clipboard.keeps),
            _ if pointing::is_changed(settings, key, said) => {}
            _ if keys::is_changed(&mut settings.keys, key, said) => {}
            _ => screens::changed(settings, &self.screens, key, said),
        }
    }

    fn of_the_look(&self) -> Vec<Field> {
        let Settings {
            appearance,
            wallpaper,
            text,
            icons,
            windows,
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
        let a_colour = |chosen: &str| {
            let chosen = FOLDER_COLOURS
                .iter()
                .find(|name| name.to_lowercase() == chosen)
                .unwrap_or(&AS_THE_PACK);

            Control::Pick(Pick {
                options: FOLDER_COLOURS
                    .iter()
                    .chain([&AS_THE_PACK])
                    .map(ToString::to_string)
                    .collect(),
                chosen: (*chosen).to_owned(),
                sought: "Look for a colour",
                nothing: "No colour is called that",
                heading: "Colours",
                are_families: false,
                is_beside: false,
            })
        };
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
                group: "Icons",
                ..Field::new(
                    FOLDERS,
                    "Folders",
                    "Their colour, where the icons come in several as those of Papirus do",
                    a_colour(&icons.folders),
                    &a_colour(&usual.icons.folders),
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
            Field {
                group: "Title bars",
                ..Field::new(
                    TITLE_BARS,
                    "Size",
                    "How thick the upper edge of windows is",
                    choice(&THICK, windows.title_bars),
                    &choice(&THICK, usual.windows.title_bars),
                )
            },
            Field {
                group: "Title bars",
                ..Field::new(
                    BAR_ICONS,
                    "Icon",
                    "The icon of the program before the title. A click on it opens the menu of the window, two close it",
                    Control::switch(windows.shows_icons),
                    &Control::switch(usual.windows.shows_icons),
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

            Control::Text(
                names.join(", "),
                "start, desktops, windows, space, signs, day, time",
            )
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
                    ON,
                    "Screen",
                    "The screen it is on. While that one is not there, the first one",
                    self.a_screen(panel.screen.as_deref()),
                    &self.a_screen(None),
                )
            },
            Field {
                group: "Place",
                ..Field::new(
                    EVERYWHERE,
                    "On every screen",
                    "One on each screen instead of a single one",
                    Control::switch(panel.is_everywhere),
                    &Control::switch(usual.is_everywhere),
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
                group: "Windows",
                ..Field::new(
                    ITS_WINDOWS,
                    "Those of its screen",
                    "Where there is a panel on every screen, each shows only the windows there",
                    Control::switch(panel.shows_only_its_windows),
                    &Control::switch(usual.shows_only_its_windows),
                )
            },
            Field {
                group: "Desktops",
                ..Field::new(
                    DESKS,
                    "How many",
                    "Places to spread windows over. Super, Ctrl and an arrow go from one to the next",
                    desks(self.settings.desks.there_are()),
                    &desks(Desks::default().count),
                )
            },
            Field {
                group: "Parts",
                ..Field::new(
                    PARTS,
                    "Parts",
                    "What it holds, in this order: start, desktops, windows, space, signs, day, time",
                    parts(&panel.parts),
                    &parts(&usual.parts),
                )
            },
            Field {
                group: "Time",
                ..Field::new(
                    HOURS,
                    "Hours",
                    "How far they are counted, here and wherever a time is told",
                    choice(&COUNTED, self.settings.time.hours),
                    &choice(&COUNTED, Hours::default()),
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

    fn a_screen(&self, chosen: Option<&str>) -> Control {
        let here = self.screens.iter().map(Named::name);
        let away = chosen.filter(|chosen| here.clone().all(|name| name != *chosen));
        let options = [THE_FIRST].into_iter().chain(here).chain(away);

        Control::Pick(Pick {
            options: options.map(str::to_owned).collect(),
            chosen: chosen.unwrap_or(THE_FIRST).to_owned(),
            sought: "Look for a screen",
            nothing: "No screen is called that",
            heading: "Screens",
            are_families: false,
            is_beside: false,
        })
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
            section: screens::SECTION,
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

fn of_what_is_copied(clipboard: &Clipboard) -> Field {
    let kept = |count: u32| number(count, (0, Clipboard::MOST), "");

    Field {
        section: 5,
        group: "Clipboard",
        ..Field::new(
            KEEPS,
            "Remembered",
            "How much of what was copied Super and V offer again. Passwords never are",
            kept(clipboard.keeps),
            &kept(Clipboard::default().keeps),
        )
    }
}

fn of_what_keys_do(keyboard: &Keyboard) -> Vec<Field> {
    let usual = Keyboard::default();
    let (a_second, after) = keyboard.repeats();
    let waits = |after: u32| {
        let Control::Number(number) = number(
            after,
            (Keyboard::SHORTEST_WAIT, Keyboard::LONGEST_WAIT),
            "ms",
        ) else {
            return Control::switch(false);
        };

        Control::Number(Number {
            step: 50.0,
            ..number
        })
    };
    let times = |count: u32| number(count, (0, Keyboard::FASTEST), "/s");

    [
        Field::new(
            REPEATS_AFTER,
            "Repeats after",
            "How long a key is held before it types again",
            waits(after),
            &waits(usual.repeats_after),
        ),
        Field::new(
            REPEATS_A_SECOND,
            "Repeats",
            "How often it types from then on. With 0 it types once",
            times(a_second),
            &times(usual.repeats_a_second),
        ),
        Field::new(
            NUMBERS,
            "Num Lock from the start",
            "The keys on the right type numbers",
            Control::switch(keyboard.locks_numbers),
            &Control::switch(usual.locks_numbers),
        ),
    ]
    .into_iter()
    .map(|field| Field {
        section: 5,
        group: "Keys",
        ..field
    })
    .collect()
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
            (
                "Panel",
                Icon::Window,
                vec!["Place", "Windows", "Desktops", "Parts", "Time"],
            ),
            ("Start menu", Icon::Start, vec!["Menu"]),
            ("Notifications", Icon::Bell, vec!["Shown"]),
            ("Screens", Icon::Maximize, screens::groups(&self.screens)),
            ("Keyboard", Icon::Keys, vec!["Layout", "Keys", "Clipboard"]),
            (
                "Mouse and touchpad",
                Icon::Pointer,
                pointing::GROUPS.to_vec(),
            ),
            ("Shortcuts", Icon::Arrow, keys::GROUPS.to_vec()),
            ("Start-up", Icon::Power, Vec::new()),
            ("Sound", Icon::Loud, Vec::new()),
            ("Network", Icon::Globe, Vec::new()),
            ("Bluetooth", Icon::Bluetooth, Vec::new()),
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
            .chain(screens::fields(&self.settings, &self.screens))
            .chain(self.of_rest())
            .chain(self.of_the_keyboard())
            .chain(of_what_keys_do(&self.settings.keyboard))
            .chain([of_what_is_copied(&self.settings.clipboard)])
            .chain(pointing::fields(&self.settings))
            .chain(keys::fields(&self.settings.keys))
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

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Icon(icon) => self.icon = icon,
            Message::Beginning(asked) => self.beginning.take(asked, desk),
            message => self.connections.take(message, &desk.post()),
        }
    }

    fn view_of_the_section(&self, section: usize) -> Option<Element<Message>> {
        if section == beginning::SECTION {
            return Some(self.beginning.view());
        }

        self.connections.view(Connection::at(section)?)
    }

    fn section_turned(&mut self, section: Option<usize>, desk: &mut Desk<Message>) {
        if section == Some(beginning::SECTION) {
            self.beginning.look();
        }

        self.connections
            .turn_to(section.and_then(Connection::at), &desk.post());
    }

    fn icon(&self) -> Option<Picture> {
        self.icon.clone()
    }

    fn begin(&mut self, desk: &mut Desk<Message>) {
        self.look_for_the_icon(desk);
    }

    fn settled(&mut self, settings: &Settings, desk: &mut Desk<Message>) {
        let looks = |settings: &Settings| (settings.icons.theme.clone(), settings.appearance);
        let looks_else = looks(&self.settings) != looks(settings);

        self.settings = settings.clone();

        if looks_else {
            self.look_for_the_icon(desk);
        }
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
                let before = self.settings.screens.clone();

                self.change(&key, &said);

                if key == PICTURE
                    && let Some(path) = &self.settings.wallpaper.picture
                    && !path.is_file()
                {
                    desk.say(format!("There is no file {}", path.display()));
                }

                if self.is_kept
                    && let Err(error) = self.keep(&before)
                {
                    desk.say(format!("This was not saved: {error}"));
                }
            }

            Asked::Leave => desk.close(),
            Asked::Copy { .. } | Asked::Press { .. } => {}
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

fn desks(count: u32) -> Control {
    number(count, (1, Desks::MOST), "")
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

fn main() -> ExitCode {
    vde_core::outcome("vde-settings", done())
}

fn done() -> Result<()> {
    if env::args().nth(1).as_deref() == Some(keeping::ASKED_BY) {
        return keeping::ask();
    }

    let settings = Settings::load()?;
    let screens = screens_here().map_err(vde_toolkit::Error::from)?;

    Ok(vde_toolkit::run(SettingsApp {
        beginning: Beginning::default(),
        connections: Connections::default(),
        settings,
        choices: Choices::here(),
        screens: screens.into_iter().map(Named::of).collect(),
        is_kept: true,
        icon: None,
        keeping: None,
    })?)
}

#[cfg(test)]
mod tests {
    use vde_config::{Part, Settings};
    use vde_theme::Appearance;
    use vde_toolkit::{
        App, Desk,
        wayland::ScreenHere,
        widgets::{Asked, Book, Said},
    };

    use super::{
        APPEARANCE, Beginning, Choices, Connections, FONT, LAYOUT, Named, OPTIONS, PARTS, SECONDS,
        SettingsApp, USUAL,
    };

    #[test]
    fn a_change_is_worn_at_once_and_can_be_taken_back() {
        let mut app = SettingsApp {
            beginning: Beginning::default(),
            connections: Connections::default(),
            settings: Settings::default(),
            choices: Choices::default(),
            screens: vec![Named::of(ScreenHere {
                name: "DP-1".to_owned(),
                ..ScreenHere::default()
            })],
            is_kept: false,
            icon: None,
            keeping: None,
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
            beginning: Beginning::default(),
            connections: Connections::default(),
            settings: Settings::default(),
            choices: Choices::default(),
            screens: Vec::new(),
            is_kept: false,
            icon: None,
            keeping: None,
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
            beginning: Beginning::default(),
            connections: Connections::default(),
            settings: Settings::default(),
            choices: Choices::default(),
            screens: Vec::new(),
            is_kept: false,
            icon: None,
            keeping: None,
        };
        let text = |text: &str| Said::Text(text.to_owned());

        app.change("scale.DP-1", &Said::Fraction(1.5));
        app.change(LAYOUT, &text(" us,it "));
        app.change(OPTIONS, &text("ctrl:nocaps, ,compose:ralt"));
        app.change("pointer.speed", &Said::Fraction(-0.5));
        app.change("touchpad.taps", &Said::Yes(false));

        assert_eq!(app.settings.screens["DP-1"].scale, Some(1.5));
        assert_eq!(app.settings.keyboard.layout.as_deref(), Some("us,it"));
        assert_eq!(
            app.settings.keyboard.options,
            ["ctrl:nocaps", "compose:ralt"]
        );

        assert_eq!(app.settings.pointer.speed, -0.5);
        assert!(!app.settings.touchpad.taps);

        app.change("pointer.speed", &Said::AsMade);
        app.change("touchpad.taps", &Said::AsMade);
        app.change("scale.DP-1", &Said::Fraction(0.0));
        app.change(LAYOUT, &Said::AsMade);
        app.change(OPTIONS, &text(""));

        assert_eq!(app.settings.screens["DP-1"].scale, None);
        assert_eq!(app.settings.keyboard, Settings::default().keyboard);
        assert_eq!(app.settings.pointer, Settings::default().pointer);
        assert_eq!(app.settings.touchpad, Settings::default().touchpad);
    }
}
