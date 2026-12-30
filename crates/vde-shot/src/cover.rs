use std::{rc::Rc, sync::mpsc::Sender};

use vde_core::{Chord, Key, Modifiers, Picture, Rgb};
use vde_toolkit::{
    App, Command, Desk, Drawn, Element, Place, Stroke,
    widgets::{Icon, Ink, Rect, Sketch},
};

use crate::part::colour_at;

#[derive(Clone, Debug)]
pub enum Message {
    Stroke(Stroke),
    Nothing,
}

pub struct Cover {
    picture: Picture,
    says: Sender<Option<[u8; 3]>>,
    over: Option<(f32, f32)>,
}

impl Cover {
    pub const fn over(picture: Picture, says: Sender<Option<[u8; 3]>>) -> Self {
        Self {
            picture,
            says,
            over: None,
        }
    }

    fn colour(&self) -> Option<[u8; 3]> {
        let (x, y) = self.pixel()?;

        colour_at(&self.picture, (x, y))
    }

    fn pixel(&self) -> Option<(i32, i32)> {
        let (across, down) = self.over?;
        let size = self.picture.size;
        let along = |share: f32, length: i32| ((share * length as f32) as i32).min(length - 1);

        Some((along(across, size.width), along(down, size.height)))
    }

    fn say(&self, picked: Option<[u8; 3]>, desk: &mut Desk<Message>) {
        let _ = self.says.send(picked);

        desk.close();
    }
}

impl App for Cover {
    type Message = Message;

    fn title(&self) -> String {
        "A picture of the screen".to_owned()
    }

    fn place(&self) -> Place {
        Place::Cover
    }

    fn view(&self) -> Element<Message> {
        let picture = self.picture.clone();
        let (pixel, colour) = (self.pixel(), self.colour());

        Element::Drawn(Drawn {
            wide: None,
            tall: 0.0,
            draw: Rc::new(move |screen, on| {
                on.picture(screen, &picture);

                if let (Some(pixel), Some(colour)) = (pixel, colour) {
                    draw_a_glass((screen, on), &picture, pixel, colour);
                }

                draw_a_hint(screen, on, "Click a colour. Escape takes none");
            }),
        })
        .stroked(Message::Stroke)
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Stroke(
                Stroke::Over { across, down }
                | Stroke::Begins { across, down }
                | Stroke::Goes { across, down },
            ) => self.over = Some((across, down)),

            Message::Stroke(Stroke::Ends) => {
                if let Some(colour) = self.colour() {
                    self.say(Some(colour), desk);
                }
            }

            Message::Nothing => self.say(None, desk),
        }
    }

    fn asked_to_close(&mut self, desk: &mut Desk<Message>) {
        self.say(None, desk);
    }

    fn commands(&self) -> Vec<Command<Message>> {
        vec![
            Command::new(Icon::Close, "Take nothing", Message::Nothing)
                .on(Chord::new(Modifiers::NONE, Key::Escape)),
        ]
    }
}

pub fn draw_a_pill(at: Rect, on: &mut Sketch<'_>, text: &str) {
    let (ground, ink) = (on.wear.raised, on.wear.text);

    on.card(at, ground, at.height / 2.0);
    on.middle(at, text, Ink::of(ink, ground));
}

pub fn draw_a_hint(screen: Rect, on: &mut Sketch<'_>, text: &str) {
    const FROM_THE_EDGE: f32 = 72.0;

    let (width, height) = (on.measure.width_of(text) + on.of(36.0), on.of(34.0));

    let at = Rect::new(
        (screen.x + (screen.width - width) / 2.0).round(),
        (screen.bottom() - on.of(FROM_THE_EDGE)).round(),
        width.ceil(),
        height,
    );

    draw_a_pill(at, on, text);
}

fn draw_a_glass(
    (screen, on): (Rect, &mut Sketch<'_>),
    picture: &Picture,
    (x, y): (i32, i32),
    [red, green, blue]: [u8; 3],
) {
    const REACH: i32 = 5;
    const SIDE: f32 = 11.0;

    let side = on.of(SIDE).round();
    let across = side * (2 * REACH + 1) as f32;
    let (label, away) = (on.of(30.0), on.of(20.0));
    let size = picture.size;
    let (at_x, at_y) = (
        screen.x + (x as f32 + 0.5) / size.width as f32 * screen.width,
        screen.y + (y as f32 + 0.5) / size.height as f32 * screen.height,
    );

    let left = if at_x + away + across > screen.right() {
        at_x - away - across
    } else {
        at_x + away
    };
    let top = if at_y + away + across + label > screen.bottom() {
        at_y - away - across - label
    } else {
        at_y + away
    };

    let glass = Rect::new(left.round(), top.round(), across, across + label);
    let (ground, ink, accent) = (on.wear.raised, on.wear.text, on.wear.accent);

    on.card(glass, ground, 0.0);

    for down in -REACH..=REACH {
        for right in -REACH..=REACH {
            if let Some([red, green, blue]) = colour_at(picture, (x + right, y + down)) {
                let cell = Rect::new(
                    glass.x + (right + REACH) as f32 * side,
                    glass.y + (down + REACH) as f32 * side,
                    side,
                    side,
                );

                on.fill(cell, Rgb::new(red, green, blue), 0.0);
            }
        }
    }

    let middle = Rect::new(
        glass.x + REACH as f32 * side,
        glass.y + REACH as f32 * side,
        side,
        side,
    );
    let named = Rect::new(glass.x, glass.y + across, across, label);
    let width = on.of(2.0);

    on.border(middle, accent, 0.0, width);
    on.middle(
        named,
        &format!("#{red:02x}{green:02x}{blue:02x}"),
        Ink::of(ink, ground),
    );
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use vde_core::{Pixels, Size};
    use vde_toolkit::{App, Desk, Stroke};

    use super::{Cover, Message};

    #[test]
    fn a_colour_is_that_of_the_pixel_and_escape_takes_none() {
        let mut pixels = Pixels::clear(Size {
            width: 100,
            height: 100,
        });

        pixels.bytes.fill(9);

        let (says, said) = channel();
        let mut cover = Cover::over(pixels.into(), says);
        let mut desk = Desk::default();

        for stroke in [
            Stroke::Begins {
                across: 1.0,
                down: 1.0,
            },
            Stroke::Ends,
        ] {
            cover.update(Message::Stroke(stroke), &mut desk);
        }

        assert_eq!(said.try_recv(), Ok(Some([9, 9, 9])));

        cover.update(Message::Nothing, &mut desk);

        assert_eq!(said.try_recv(), Ok(None));
    }
}
