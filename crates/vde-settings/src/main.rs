mod error;

use std::{env, path::PathBuf, process::ExitCode};

use vde_config::Settings;
use vde_core::Edge;
use vde_theme::Appearance;
use vde_toolkit::{
    App, Desk, Element,
    wayland::{ScreenHere, screens_here},
    widgets::{Asked, Book, Control, Field, Icon, Said, Section},
};

use crate::error::Result;

const APPEARANCE: &str = "appearance";
const EDGE: &str = "panel.edge";
const PICTURE: &str = "wallpaper.picture";
const LAYOUT: &str = "keyboard.layout";
const VARIANT: &str = "keyboard.variant";
const OPTIONS: &str = "keyboard.options";
const SCALE: &str = "scale.";

struct SettingsApp {
    settings: Settings,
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
        let text = match said {
            Said::Text(text) => text.trim(),
            _ => "",
        };

        match key {
            APPEARANCE => {
                self.settings.appearance = named(&looks(), text).unwrap_or(usual.appearance);
            }
            EDGE => self.settings.panel.edge = named(&edges(), text).unwrap_or(usual.panel.edge),
            PICTURE => {
                self.settings.wallpaper.picture = (!text.is_empty()).then(|| whole_path(text));
            }
            LAYOUT => {
                self.settings.keyboard.layout = (!text.is_empty()).then(|| text.to_owned());
            }
            VARIANT => text.clone_into(&mut self.settings.keyboard.variant),
            OPTIONS => {
                self.settings.keyboard.options = text
                    .split(',')
                    .map(str::trim)
                    .filter(|option| !option.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
            _ => {
                if let Some(screen) = key.strip_prefix(SCALE) {
                    self.settings
                        .screens
                        .entry(screen.to_owned())
                        .or_default()
                        .scale = match said {
                        Said::Fraction(scale) if *scale > 0.0 => Some(*scale),
                        _ => None,
                    };
                }
            }
        }
    }

    fn scale_of(&self, screen: &str) -> Option<f64> {
        self.settings.screens.get(screen)?.scale
    }
}

impl Book for SettingsApp {
    fn sections(&self) -> Vec<Section> {
        [
            (
                "Appearance",
                Icon::Look,
                vec!["Colours", "Wallpaper", "Panel"],
            ),
            ("Screens", Icon::Window, vec!["Size"]),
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
        let usual = Settings::default();
        let keyboard = &self.settings.keyboard;
        let of_the_look = [
            (
                "Colours",
                Field::new(
                    APPEARANCE,
                    "Appearance",
                    "Whether windows are dark or light",
                    choice(&looks(), self.settings.appearance),
                    &choice(&looks(), usual.appearance),
                ),
            ),
            (
                "Wallpaper",
                Field::new(
                    PICTURE,
                    "Picture",
                    "A PNG, JPEG, WebP or SVG file. Without one there are hills",
                    Control::Text(
                        self.settings
                            .wallpaper
                            .picture
                            .as_ref()
                            .map(|path| path.display().to_string())
                            .unwrap_or_default(),
                        "~/Pictures/a.jpg",
                    ),
                    &Control::Text(String::new(), "~/Pictures/a.jpg"),
                ),
            ),
            (
                "Panel",
                Field::new(
                    EDGE,
                    "Place",
                    "The edge of the screen the panel lies along",
                    choice(&edges(), self.settings.panel.edge),
                    &choice(&edges(), usual.panel.edge),
                ),
            ),
        ];
        let of_the_keyboard = [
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
        ];

        let look = of_the_look
            .into_iter()
            .map(|(group, field)| Field { group, ..field });
        let screens = self.screens.iter().map(|screen| Field {
            section: 1,
            group: "Size",
            ..Field::new(
                &format!("{SCALE}{}", screen.name),
                screen.label,
                "How large everything on this screen is",
                scale(self.scale_of(&screen.name)),
                &scale(None),
            )
        });
        let keyboard = of_the_keyboard
            .into_iter()
            .map(|(key, label, about, text, unless)| Field {
                section: 2,
                group: "Layout",
                ..Field::new(
                    key,
                    label,
                    about,
                    Control::Text(text, unless),
                    &Control::Text(String::new(), unless),
                )
            });

        look.chain(screens).chain(keyboard).collect()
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

const fn looks() -> [(&'static str, Appearance); 2] {
    [("Dark", Appearance::Dark), ("Light", Appearance::Light)]
}

const fn edges() -> [(&'static str, Edge); 4] {
    [
        ("Bottom", Edge::Bottom),
        ("Top", Edge::Top),
        ("Left", Edge::Left),
        ("Right", Edge::Right),
    ]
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
        screens: screens.into_iter().map(Named::of).collect(),
        is_kept: true,
    })?)
}

#[cfg(test)]
mod tests {
    use vde_config::Settings;
    use vde_theme::Appearance;
    use vde_toolkit::{
        App, Desk,
        widgets::{Asked, Book, Said},
    };

    use super::{APPEARANCE, LAYOUT, Named, OPTIONS, SettingsApp};

    #[test]
    fn a_change_is_worn_at_once_and_can_be_taken_back() {
        let mut app = SettingsApp {
            settings: Settings::default(),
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
    fn a_screen_and_the_keyboard_are_set_and_taken_back() {
        let mut app = SettingsApp {
            settings: Settings::default(),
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
