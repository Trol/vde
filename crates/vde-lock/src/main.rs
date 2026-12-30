use std::process::ExitCode;

use vde_toolkit::{App, Element};

struct Lock;

enum Message {}

impl App for Lock {
    type Message = Message;

    fn title(&self) -> String {
        "Lock".to_owned()
    }

    fn view(&self) -> Element<Message> {
        Element::title("Locked")
    }

    fn update(&mut self, message: Message) {
        match message {}
    }
}

fn main() -> ExitCode {
    vde_core::outcome("vde-lock", vde_toolkit::run(Lock))
}
