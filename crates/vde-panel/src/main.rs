use std::process::ExitCode;

use vde_toolkit::{App, Element};

struct Panel;

enum Message {}

impl App for Panel {
    type Message = Message;

    fn title(&self) -> String {
        "Panel".to_owned()
    }

    fn view(&self) -> Element<Message> {
        Element::Row(vec![Element::label("VDE")])
    }

    fn update(&mut self, message: Message) {
        match message {}
    }
}

fn main() -> ExitCode {
    vde_core::outcome("vde-panel", vde_toolkit::run(Panel))
}
