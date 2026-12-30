use std::{
    env, io,
    process::{Child, Command},
    rc::Rc,
    thread,
    time::Duration,
};

use vde_core::{Chord, Key, Modifiers};
use vde_toolkit::{
    App, Command as Named, Desk, Drawn, Element, Place,
    wayland::screens_here,
    widgets::{Icon, Ink, Rect, Size},
};
use vde_words::common;

use crate::{error::Result, words};

pub const ASKED_BY: &str = "--numbers";

struct Number {
    number: String,
    name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Passed;

pub fn begin() -> io::Result<Child> {
    Command::new(env::current_exe()?).arg(ASKED_BY).spawn()
}

pub fn show() -> Result<()> {
    let names: Vec<String> = screens_here()
        .map_err(vde_toolkit::Error::from)?
        .into_iter()
        .map(|screen| screen.name)
        .collect();

    Ok(vde_toolkit::run_on_each_named_screen(move |screen| {
        let name = screen.unwrap_or_default();
        let number = names
            .iter()
            .position(|known| *known == name)
            .map(|at| vde_words::numbers().whole(at as u64 + 1))
            .unwrap_or_default();

        Number { number, name }
    })?)
}

impl App for Number {
    type Message = Passed;

    fn title(&self) -> String {
        words::screen_number_title().to_owned()
    }

    fn place(&self) -> Place {
        Place::Overlay
    }

    fn begin(&mut self, desk: &mut Desk<Passed>) {
        const SHOWN_FOR: Duration = Duration::from_secs(3);

        let post = desk.post();

        thread::spawn(move || {
            thread::sleep(SHOWN_FOR);
            post.send(Passed)
        });
    }

    fn view(&self) -> Element<Passed> {
        const WIDE: f32 = 168.0;
        const TALL: f32 = 150.0;

        let (number, name) = (self.number.clone(), self.name.clone());

        let card = Element::Drawn(Drawn {
            wide: Some(WIDE),
            tall: TALL,
            draw: Rc::new(move |within, on| {
                let wear = *on.wear;
                let radius = on.of(16.0);
                let thick = on.of(2.0);
                let upper = Rect {
                    height: within.height * 0.72,
                    ..within
                };
                let lower = Rect {
                    y: within.y + within.height * 0.66,
                    height: within.height * 0.24,
                    ..within
                };

                on.fill(within, wear.ground, radius);
                on.border(within, wear.accent, radius, thick);
                on.middle(
                    upper,
                    &number,
                    Ink::of(wear.accent, wear.ground).sized(Size::Huge).bold(),
                );
                on.middle(lower, &name, Ink::of(wear.faint, wear.ground));
            }),
        });

        Element::column(vec![
            Element::Spread,
            Element::row(vec![Element::Spread, card, Element::Spread]),
            Element::Spread,
        ])
    }

    fn commands(&self) -> Vec<Named<Passed>> {
        [Key::Escape, Key::Enter]
            .map(|key| {
                Named::new(Icon::Close, common::close(), Passed)
                    .on(Chord::new(Modifiers::NONE, key))
            })
            .into()
    }

    fn update(&mut self, _: Passed, desk: &mut Desk<Passed>) {
        desk.close();
    }
}
