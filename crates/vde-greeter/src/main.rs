use std::process::ExitCode;

use vde_toolkit::{App, Element};

struct Greeter;

enum Message {}

impl App for Greeter {
    type Message = Message;

    fn title(&self) -> String {
        "Greeter".to_owned()
    }

    fn view(&self) -> Element<Message> {
        Element::title("Welcome")
    }

    fn update(&mut self, message: Message) {
        match message {}
    }
}

fn main() -> ExitCode {
    vde_core::outcome("vde-greeter", vde_toolkit::run(Greeter))
}
