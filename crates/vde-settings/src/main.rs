mod error;

use std::process::ExitCode;

use vde_config::Settings;
use vde_theme::Appearance;
use vde_toolkit::{
    App, Desk, Element,
    widgets::{Asked, Book, Control, Field, Icon, Said, Section},
};

use crate::error::Result;

const APPEARANCE: &str = "appearance";
const DARK: &str = "dark";
const LIGHT: &str = "light";

struct SettingsApp {
    settings: Settings,
}

#[derive(Clone, Copy, Debug)]
enum Message {}

impl SettingsApp {
    fn change(&mut self, key: &str, said: &Said) {
        if key != APPEARANCE {
            return;
        }

        match said {
            Said::Text(name) if name == LIGHT => self.settings.appearance = Appearance::Light,
            Said::Text(name) if name == DARK => self.settings.appearance = Appearance::Dark,
            Said::AsMade => self.settings.appearance = Settings::default().appearance,
            _ => {}
        }
    }
}

impl Book for SettingsApp {
    fn sections(&self) -> Vec<Section> {
        vec![Section {
            name: "Appearance",
            icon: Icon::Look,
            groups: vec!["Colours"],
            head: None,
        }]
    }

    fn fields(&self) -> Vec<Field> {
        vec![Field {
            group: "Colours",
            ..Field::new(
                APPEARANCE,
                "Appearance",
                "Whether windows are dark or light",
                control_of(self.settings.appearance),
                &control_of(Settings::default().appearance),
            )
        }]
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

    fn appearance(&self) -> Option<Appearance> {
        Some(self.settings.appearance)
    }

    fn book(&self) -> Option<&dyn Book> {
        Some(self)
    }

    fn book_asked(&mut self, asked: Asked, desk: &mut Desk<Message>) {
        match asked {
            Asked::Change { key, said } => self.change(&key, &said),
            Asked::Leave => desk.close(),
            Asked::Copy { .. } | Asked::Press { .. } => {}
        }
    }
}

fn control_of(appearance: Appearance) -> Control {
    let chosen = match appearance {
        Appearance::Dark => 0,
        Appearance::Light => 1,
    };

    Control::Choice(
        vec![
            ("Dark", Said::Text(DARK.to_owned())),
            ("Light", Said::Text(LIGHT.to_owned())),
        ],
        chosen,
    )
}

fn main() -> ExitCode {
    vde_core::outcome("vde-settings", done())
}

fn done() -> Result<()> {
    let settings = Settings::load()?;

    Ok(vde_toolkit::run(SettingsApp { settings })?)
}

#[cfg(test)]
mod tests {
    use vde_config::Settings;
    use vde_theme::Appearance;
    use vde_toolkit::{
        App, Desk,
        widgets::{Asked, Book, Said},
    };

    use super::{APPEARANCE, SettingsApp};

    #[test]
    fn a_change_is_worn_at_once_and_can_be_taken_back() {
        let mut app = SettingsApp {
            settings: Settings::default(),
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
}
