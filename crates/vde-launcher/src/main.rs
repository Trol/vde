use std::process::ExitCode;

use vde_toolkit::{App, Desk, Element, Place};

struct Launcher;

#[derive(Clone, Copy, Debug)]
enum Message {}

impl App for Launcher {
    type Message = Message;

    fn title(&self) -> String {
        "Launcher".to_owned()
    }

    fn place(&self) -> Place {
        Place::NoneYet
    }

    fn view(&self) -> Element<Message> {
        Element::title("Applications")
    }

    fn update(&mut self, message: Message, _: &mut Desk<Message>) {
        match message {}
    }
}

fn main() -> ExitCode {
    vde_core::outcome("vde-launcher", vde_toolkit::run(Launcher))
}
