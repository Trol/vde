use std::process::ExitCode;

use vde_toolkit::{App, Desk, Element, Place};

struct Lock;

#[derive(Clone, Copy, Debug)]
enum Message {}

impl App for Lock {
    type Message = Message;

    fn title(&self) -> String {
        "Lock".to_owned()
    }

    fn place(&self) -> Place {
        Place::NoneYet
    }

    fn view(&self) -> Element<Message> {
        Element::title("Locked")
    }

    fn update(&mut self, message: Message, _: &mut Desk<Message>) {
        match message {}
    }
}

fn main() -> ExitCode {
    vde_core::outcome("vde-lock", vde_toolkit::run(Lock))
}
