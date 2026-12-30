use std::process::ExitCode;

use vde_toolkit::{App, Desk, Element, Place};

struct Panel;

#[derive(Clone, Copy, Debug)]
enum Message {}

impl App for Panel {
    type Message = Message;

    fn title(&self) -> String {
        "Panel".to_owned()
    }

    fn place(&self) -> Place {
        Place::Shell
    }

    fn view(&self) -> Element<Message> {
        Element::row(vec![Element::text("VDE")])
    }

    fn update(&mut self, message: Message, _: &mut Desk<Message>) {
        match message {}
    }
}

fn main() -> ExitCode {
    vde_core::outcome("vde-panel", vde_toolkit::run(Panel))
}
