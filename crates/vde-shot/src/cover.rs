use std::{rc::Rc, sync::mpsc::Sender};

use vde_core::{Chord, Key, Modifiers, Picture, Rgb};
use vde_toolkit::{
    App, Command, Desk, Drawn, Element, Place, Stroke,
    widgets::{Icon, Ink, Rect, Sketch},
};

use crate::part::{Share, colour_at};

const DIM: f32 = 0.45;
const BLACK: Rgb = Rgb::new(0, 0, 0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    APart,
    AColour,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Picked {
    Part { screen: usize, share: Share },
    Colour([u8; 3]),
    Nothing,
}

#[derive(Clone, Debug)]
pub enum Message {
    Stroke(Stroke),
    TheWhole,
    Nothing,
}

pub struct Cover {
    pub screen: usize,
    pub picture: Picture,
    pub windows: Vec<Share>,
    pub wanted: Wanted,
    pub says: Sender<Picked>,
    over: Option<(f32, f32)>,
    from: Option<(f32, f32)>,
}

impl Cover {
    pub fn over(
        (screen, picture): (usize, Picture),
        windows: Vec<Share>,
        wanted: Wanted,
        says: Sender<Picked>,
    ) -> Self {
        Self {
            screen,
            picture,
            windows,
            wanted,
            says,
            over: None,
            from: None,
        }
    }

    fn drawn(&self) -> Option<Share> {
        const LEAST: f32 = 4.0;

        let (from, to) = (self.from?, self.over?);
        let size = self.picture.size;

        let is_large = (from.0 - to.0).abs() * size.width as f32 > LEAST
            || (from.1 - to.1).abs() * size.height as f32 > LEAST;

        is_large.then(|| Share::between(from, to))
    }

    fn chosen(&self) -> Option<Share> {
        self.drawn().or_else(|| {
            let over = self.over?;

            Some(
                self.windows
                    .iter()
                    .find(|window| window.holds(over))
                    .copied()
                    .unwrap_or(Share::WHOLE),
            )
        })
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

    fn say(&self, picked: Picked, desk: &mut Desk<Message>) {
        let _ = self.says.send(picked);

        desk.close();
    }

    fn takes(&self, desk: &mut Desk<Message>) {
        let picked = match self.wanted {
            Wanted::AColour => self.colour().map(Picked::Colour),
            Wanted::APart => self.chosen().map(|share| Picked::Part {
                screen: self.screen,
                share,
            }),
        };

        if let Some(picked) = picked {
            self.say(picked, desk);
        }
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
        let chosen = self.chosen();
        let is_drawn = self.drawn().is_some();
        let (wanted, pixel, colour) = (self.wanted, self.pixel(), self.colour());

        Element::Drawn(Drawn {
            wide: None,
            tall: 0.0,
            draw: Rc::new(move |screen, on| {
                on.picture(screen, &picture);

                if wanted == Wanted::AColour {
                    if let (Some(pixel), Some(colour)) = (pixel, colour) {
                        draw_a_glass((screen, on), &picture, pixel, colour);
                    }

                    draw_a_hint(screen, on, "Click a colour. Escape takes none");
                    return;
                }

                let share = chosen.unwrap_or(Share::WHOLE);
                let part = Rect::new(
                    (screen.x + share.left * screen.width).round(),
                    (screen.y + share.top * screen.height).round(),
                    ((share.right - share.left) * screen.width).round(),
                    ((share.bottom - share.top) * screen.height).round(),
                );

                draw_what_is_left(screen, part, on);

                if is_drawn {
                    let size = share.of(picture.size).size;

                    draw_a_label(
                        (screen, part),
                        on,
                        &format!("{} × {}", size.width, size.height),
                    );
                } else {
                    draw_a_hint(
                        screen,
                        on,
                        "Drag for a part, click for a window. Enter takes the whole screen, Escape nothing",
                    );
                }
            }),
        })
        .stroked(Message::Stroke)
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Stroke(Stroke::Over { across, down }) => self.over = Some((across, down)),
            Message::Stroke(Stroke::Goes { across, down }) => self.over = Some((across, down)),
            Message::Stroke(Stroke::Ends) => self.takes(desk),
            Message::Nothing => self.say(Picked::Nothing, desk),

            Message::Stroke(Stroke::Begins { across, down }) => {
                self.over = Some((across, down));
                self.from = self.over;
            }

            Message::TheWhole => self.say(
                Picked::Part {
                    screen: self.screen,
                    share: Share::WHOLE,
                },
                desk,
            ),
        }
    }

    fn asked_to_close(&mut self, desk: &mut Desk<Message>) {
        self.say(Picked::Nothing, desk);
    }

    fn commands(&self) -> Vec<Command<Message>> {
        let plain = |key| Chord::new(Modifiers::NONE, key);
        let mut commands = vec![
            Command::new(Icon::Close, "Take nothing", Message::Nothing).on(plain(Key::Escape)),
        ];

        if self.wanted == Wanted::APart {
            commands.push(
                Command::new(Icon::Maximize, "Take the whole screen", Message::TheWhole)
                    .on(plain(Key::Enter)),
            );
        }

        commands
    }
}

fn draw_what_is_left(screen: Rect, part: Rect, on: &mut Sketch<'_>) {
    let accent = on.wear.accent;
    let width = on.of(2.0).max(1.0);

    for left in [
        Rect::new(screen.x, screen.y, screen.width, part.y - screen.y),
        Rect::new(
            screen.x,
            part.bottom(),
            screen.width,
            screen.bottom() - part.bottom(),
        ),
        Rect::new(screen.x, part.y, part.x - screen.x, part.height),
        Rect::new(
            part.right(),
            part.y,
            screen.right() - part.right(),
            part.height,
        ),
    ] {
        if left.width > 0.0 && left.height > 0.0 {
            on.faded(left, BLACK, DIM, 0.0);
        }
    }

    on.border(part, accent, 0.0, width);
}

fn draw_a_pill(at: Rect, on: &mut Sketch<'_>, text: &str) {
    let (ground, ink) = (on.wear.raised, on.wear.text);

    on.card(at, ground, at.height / 2.0);
    on.middle(at, text, Ink::of(ink, ground));
}

fn draw_a_hint(screen: Rect, on: &mut Sketch<'_>, text: &str) {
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

fn draw_a_label((screen, part): (Rect, Rect), on: &mut Sketch<'_>, text: &str) {
    let (width, height) = (on.measure.width_of(text) + on.of(24.0), on.of(26.0));
    let away = on.of(8.0);
    let below = part.bottom() + away;

    let top = if below + height > screen.bottom() {
        part.bottom() - height - away
    } else {
        below
    };
    let at = Rect::new(
        (part.right() - width).max(screen.x + away).round(),
        top.round(),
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
    use std::sync::mpsc::{Receiver, channel};

    use vde_core::{Pixels, Size};
    use vde_toolkit::{App, Desk, Stroke};

    use super::{Cover, Message, Picked, Wanted};
    use crate::part::Share;

    const WINDOW: Share = Share {
        left: 0.25,
        top: 0.25,
        right: 0.75,
        bottom: 0.75,
    };

    fn cover(wanted: Wanted) -> (Cover, Receiver<Picked>) {
        let (says, said) = channel();
        let mut pixels = Pixels::clear(Size {
            width: 100,
            height: 100,
        });

        pixels.bytes.fill(9);

        (
            Cover::over((3, pixels.into()), vec![WINDOW], wanted, says),
            said,
        )
    }

    fn after(cover: &mut Cover, strokes: &[Stroke]) {
        for stroke in strokes {
            cover.update(Message::Stroke(*stroke), &mut Desk::default());
        }
    }

    #[test]
    fn what_is_dragged_over_is_taken_and_a_click_takes_the_window_or_the_screen() {
        let begins = |across, down| Stroke::Begins { across, down };
        let goes = |across, down| Stroke::Goes { across, down };
        let part = |share| Ok(Picked::Part { screen: 3, share });

        let (mut dragged, said) = cover(Wanted::APart);

        after(
            &mut dragged,
            &[begins(0.5, 0.5), goes(0.1, 0.9), Stroke::Ends],
        );

        assert_eq!(
            said.try_recv(),
            part(Share::between((0.1, 0.5), (0.5, 0.9)))
        );

        let (mut clicked, said) = cover(Wanted::APart);

        after(
            &mut clicked,
            &[begins(0.5, 0.5), goes(0.51, 0.5), Stroke::Ends],
        );

        assert_eq!(said.try_recv(), part(WINDOW));

        let (mut beside, said) = cover(Wanted::APart);

        after(&mut beside, &[begins(0.1, 0.1), Stroke::Ends]);

        assert_eq!(said.try_recv(), part(Share::WHOLE));
    }

    #[test]
    fn a_colour_is_that_of_the_pixel_and_escape_takes_none() {
        let (mut clicked, said) = cover(Wanted::AColour);

        after(
            &mut clicked,
            &[
                Stroke::Begins {
                    across: 1.0,
                    down: 1.0,
                },
                Stroke::Ends,
            ],
        );

        assert_eq!(said.try_recv(), Ok(Picked::Colour([9, 9, 9])));

        clicked.update(Message::Nothing, &mut Desk::default());

        assert_eq!(said.try_recv(), Ok(Picked::Nothing));
    }
}
