mod error;

use std::process::ExitCode;

use vde_config::Settings;
use vde_theme::Appearance;
use vde_toolkit::{App, Element};

use crate::error::Result;

struct SettingsApp {
    settings: Settings,
}

enum Message {
    SwitchAppearance,
}

impl App for SettingsApp {
    type Message = Message;

    fn title(&self) -> String {
        "Settings".to_owned()
    }

    fn view(&self) -> Element<Message> {
        let switch = match self.settings.appearance {
            Appearance::Dark => "Use the light appearance",
            Appearance::Light => "Use the dark appearance",
        };

        Element::Column(vec![
            Element::title("Appearance"),
            Element::button(switch, Message::SwitchAppearance),
        ])
    }

    fn update(&mut self, message: Message) {
        match message {
            Message::SwitchAppearance => {
                self.settings.appearance = self.settings.appearance.other();
            }
        }
    }
}

fn main() -> ExitCode {
    vde_core::outcome("vde-settings", done())
}

fn done() -> Result<()> {
    let settings = Settings::load()?;

    Ok(vde_toolkit::run(SettingsApp { settings })?)
}
