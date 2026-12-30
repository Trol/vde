use std::{process::ExitCode, rc::Rc};

use vde_scenery::Scenery;
use vde_toolkit::{App, Desk, Drawn, Element, Place, config::Settings, theme::Accent};

#[derive(Default)]
struct Wallpaper {
    scenery: Scenery,
    settings: Settings,
}

#[derive(Clone, Copy, Debug)]
enum Message {
    Ready,
}

impl Wallpaper {
    fn tell_the_accent(&mut self) {
        let accent = self.scenery.accent();
        let is_ready = accent.is_some() || self.scenery.is_of_the_theme();

        if self.settings.accent != Accent::Wallpaper
            || !is_ready
            || self.settings.wallpaper.accent == accent
        {
            return;
        }

        let done = Settings::load().and_then(|mut settings| {
            settings.wallpaper.accent = accent;
            settings.save()
        });

        self.settings.wallpaper.accent = accent;

        if let Err(error) = done {
            eprintln!("vde-wallpaper: its colour is not kept: {error}");
        }
    }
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

        self.settings = settings.clone();
        self.scenery
            .show(&settings.wallpaper, move || post.send(Message::Ready));
        self.tell_the_accent();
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
            Message::Ready => self.tell_the_accent(),
        }
    }
}

fn main() -> ExitCode {
    vde_core::outcome(
        "vde-wallpaper",
        vde_toolkit::run_on_every_screen(Wallpaper::default),
    )
}
