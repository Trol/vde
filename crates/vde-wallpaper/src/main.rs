use std::process::ExitCode;

use vde_toolkit::{App, Desk, Element, Place};

struct Wallpaper;

#[derive(Clone, Copy, Debug)]
enum Message {}

impl App for Wallpaper {
    type Message = Message;

    fn title(&self) -> String {
        "Wallpaper".to_owned()
    }

    fn place(&self) -> Place {
        Place::Shell
    }

    fn view(&self) -> Element<Message> {
        Element::column(Vec::new())
    }

    fn update(&mut self, message: Message, _: &mut Desk<Message>) {
        match message {}
    }
}

fn main() -> ExitCode {
    vde_core::outcome("vde-wallpaper", vde_toolkit::run(Wallpaper))
}
