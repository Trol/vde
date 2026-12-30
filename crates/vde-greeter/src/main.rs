use std::process::ExitCode;

use vde_toolkit::{App, Desk, Element, Place};

struct Greeter;

#[derive(Clone, Copy, Debug)]
enum Message {}

impl App for Greeter {
    type Message = Message;

    fn title(&self) -> String {
        "Greeter".to_owned()
    }

    fn place(&self) -> Place {
        Place::NoneYet
    }

    fn view(&self) -> Element<Message> {
        Element::title("Welcome")
    }

    fn update(&mut self, message: Message, _: &mut Desk<Message>) {
        match message {}
    }
}

fn main() -> ExitCode {
    vde_core::outcome("vde-greeter", vde_toolkit::run(Greeter))
}
