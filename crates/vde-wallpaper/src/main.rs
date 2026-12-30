use std::{process::ExitCode, rc::Rc};

use vde_toolkit::{
    App, Desk, Drawn, Element, Place,
    widgets::{Rect, Sketch, mixed},
};

struct Wallpaper;

#[derive(Clone, Copy, Debug)]
enum Message {}

impl App for Wallpaper {
    type Message = Message;

    fn title(&self) -> String {
        "Wallpaper".to_owned()
    }

    fn place(&self) -> Place {
        Place::Wallpaper
    }

    fn view(&self) -> Element<Message> {
        Element::Drawn(Drawn {
            wide: None,
            tall: 0.0,
            draw: Rc::new(draw_the_hills),
        })
    }

    fn update(&mut self, message: Message, _: &mut Desk<Message>) {
        match message {}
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
        vde_toolkit::run_on_every_screen(|| Wallpaper),
    )
}
