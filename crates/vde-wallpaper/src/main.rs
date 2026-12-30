use std::{process::ExitCode, rc::Rc};

use vde_scenery::Scenery;
use vde_toolkit::{App, Desk, Drawn, Element, Place, config::Settings};

#[derive(Default)]
struct Wallpaper {
    scenery: Scenery,
}

#[derive(Clone, Copy, Debug)]
enum Message {
    Ready,
}

impl App for Wallpaper {
    type Message = Message;

    fn title(&self) -> String {
        "Wallpaper".to_owned()
    }

    fn place(&self) -> Place {
        Place::Wallpaper
    }

    fn settled(&mut self, settings: &Settings, desk: &mut Desk<Message>) {
        let post = desk.post();

        self.scenery
            .show(settings.wallpaper.picture.as_deref(), move || {
                post.send(Message::Ready)
            });
    }

    fn view(&self) -> Element<Message> {
        let scenery = self.scenery.clone();

        Element::Drawn(Drawn {
            wide: None,
            tall: 0.0,
            draw: Rc::new(move |screen, on| scenery.draw(screen, on)),
        })
    }

    fn update(&mut self, message: Message, _: &mut Desk<Message>) {
        match message {
            Message::Ready => {}
        }
    }
}

fn main() -> ExitCode {
    vde_core::outcome(
        "vde-wallpaper",
        vde_toolkit::run_on_every_screen(Wallpaper::default),
    )
}
