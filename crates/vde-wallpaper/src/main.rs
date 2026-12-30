mod picture;

use std::{path::PathBuf, process::ExitCode, rc::Rc};

use vde_toolkit::{
    App, Desk, Drawn, Element, Place,
    config::Settings,
    widgets::{Rect, Sketch, mixed},
};

use crate::picture::{Hung, Seen};

#[derive(Default)]
struct Wallpaper {
    path: Option<PathBuf>,
    hung: Option<Hung>,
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
        let path = &settings.wallpaper.picture;

        if *path != self.path {
            let post = desk.post();

            self.path.clone_from(path);
            self.hung = path
                .clone()
                .map(|path| Hung::from(path, move || post.send(Message::Ready)));
        }
    }

    fn view(&self) -> Element<Message> {
        let hung = self.hung.clone();

        Element::Drawn(Drawn {
            wide: None,
            tall: 0.0,
            draw: Rc::new(
                move |screen, on| match hung.as_ref().map(|hung| hung.seen(screen)) {
                    Some(Seen::Whole(picture)) => on.picture(screen, &picture),
                    Some(Seen::NotYet) => {}
                    Some(Seen::Broken) | None => draw_the_hills(screen, on),
                },
            ),
        })
    }

    fn update(&mut self, message: Message, _: &mut Desk<Message>) {
        match message {
            Message::Ready => {}
        }
    }
}

fn draw_the_hills(screen: Rect, on: &mut Sketch<'_>) {
    const HILLS: [(f32, f32, f32, f32); 4] = [
        (0.80, 0.46, 1.10, 0.06),
        (0.14, 0.62, 0.95, 0.11),
        (0.98, 0.72, 0.90, 0.17),
        (0.46, 0.84, 1.30, 0.24),
    ];

    let wear = *on.wear;

    for (middle, top, wide, share) in HILLS {
        let side = screen.width * wide;
        let hill = Rect::new(
            screen.x + screen.width * middle - side / 2.0,
            screen.y + screen.height * top,
            side,
            side,
        );

        on.fill(hill, mixed(wear.floor, wear.accent, share), side / 2.0);
    }
}

fn main() -> ExitCode {
    vde_core::outcome(
        "vde-wallpaper",
        vde_toolkit::run_on_every_screen(Wallpaper::default),
    )
}
