mod words;

use std::process::ExitCode;

use vde_toolkit::{App, Desk, Element, Place};

struct Greeter;

#[derive(Clone, Copy, Debug)]
enum Message {}

impl App for Greeter {
    type Message = Message;

    fn title(&self) -> String {
        words::greeter().to_owned()
    }

    fn place(&self) -> Place {
        Place::NoneYet
    }

    fn view(&self) -> Element<Message> {
        Element::title(words::welcome())
    }

    fn update(&mut self, message: Message, _: &mut Desk<Message>) {
        match message {}
    }
}

fn main() -> ExitCode {
    vde_toolkit::config::speak();

    vde_core::outcome("vde-greeter", vde_toolkit::run(Greeter))
}
