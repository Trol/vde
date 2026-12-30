use std::process::ExitCode;

use vde_toolkit::{App, Element};

struct Wallpaper;

enum Message {}

impl App for Wallpaper {
    type Message = Message;

    fn title(&self) -> String {
        "Wallpaper".to_owned()
    }

    fn view(&self) -> Element<Message> {
        Element::Column(Vec::new())
    }

    fn update(&mut self, message: Message) {
        match message {}
    }
}

fn main() -> ExitCode {
    vde_core::outcome("vde-wallpaper", vde_toolkit::run(Wallpaper))
}
