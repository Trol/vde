use std::process::ExitCode;

use vde_toolkit::{App, Element};

struct Launcher;

enum Message {}

impl App for Launcher {
    type Message = Message;

    fn title(&self) -> String {
        "Launcher".to_owned()
    }

    fn view(&self) -> Element<Message> {
        Element::title("Applications")
    }

    fn update(&mut self, message: Message) {
        match message {}
    }
}

fn main() -> ExitCode {
    vde_core::outcome("vde-launcher", vde_toolkit::run(Launcher))
}
