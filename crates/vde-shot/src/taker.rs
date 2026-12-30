use std::{
    rc::Rc,
    sync::{Arc, mpsc::Sender},
    thread,
    time::{Duration, Instant},
};

use parking_lot::Mutex;
use vde_core::{Chord, Key, Modifiers, Picture, Rect, Rgb, Size};
use vde_toolkit::{
    Afloat, App, Button, Command, Desk, Drawn, Element, Place, Post, Stroke, Written,
    config::{Afterwards, Pictures},
    widgets::{self, Icon, Measure},
};

use crate::{
    board::Flat,
    cover::{draw_a_hint, draw_a_pill},
    drawing::{Drawing, Opened},
    frame::{Sides, Spot, moved, sized, spot_of},
    marks::{At, Tool, between},
    outline::{self, Scene},
    part::Share,
    tools::{self, Turn},
};

const BESIDE_THE_FRAME: f32 = 12.0;
const LABEL: f32 = 26.0;
const LABEL_AWAY: f32 = 8.0;
const OPTIONS: f32 = 38.0;

pub type Others = Arc<Mutex<Vec<(usize, Post<Message>)>>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    AsUsual,
    Copy,
    Save,
    SaveAs,
}

#[derive(Debug)]
pub struct Take {
    pub screen: usize,
    pub area: Rect,
    pub marked: Option<Flat>,
    pub how: How,
}

#[derive(Clone)]
pub enum Message {
    Stroke(Stroke),
    Opened(Arc<Opened>),
    Elsewhere,
    Over,
    Pick(Tool),
    Turn(Turn),
    Erase,
    Paint,
    Typed(Written),
    Written,
    Undo,
    Redo,
    Whole,
    Move(i32, i32),
    Size(i32, i32),
    Take(How),
    Leave,
    StepBack,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Held {
    Draws { from: At, was: Option<Rect> },
    Moves { from: At, was: Rect },
    Sizes { sides: Sides, from: At, was: Rect },
    Marks,
}

pub struct Taker {
    screen: usize,
    picture: Picture,
    windows: Vec<Rect>,
    is_adjusted: bool,
    afterwards: Afterwards,
    tools: Vec<Tool>,
    says: Sender<Option<Take>>,
    others: Others,
    over: Option<At>,
    frame: Option<Rect>,
    held: Option<Held>,
    drawing: Drawing,
    is_opening: bool,
    clicked: Option<Instant>,
}

impl Taker {
    pub fn over(
        (screen, picture): (usize, Picture),
        windows: &[Share],
        pictures: &Pictures,
        says: Sender<Option<Take>>,
        others: Others,
    ) -> Self {
        let windows = windows
            .iter()
            .map(|window| window.of(picture.size))
            .collect();

        Self {
            screen,
            picture,
            windows,
            is_adjusted: pictures.is_adjusted,
            afterwards: pictures.afterwards,
            tools: tools::all_of(pictures),
            says,
            others,
            over: None,
            frame: None,
            held: None,
            drawing: Drawing::by(pictures, Tool::Select),
            is_opening: false,
            clicked: None,
        }
    }

    fn whole(&self) -> Rect {
        let Size { width, height } = self.picture.size;

        Rect::new(0, 0, width, height)
    }

    fn at(&self, across: f32, down: f32) -> At {
        let Size { width, height } = self.picture.size;

        At::new(across * width as f32, down * height as f32)
    }

    fn under_the_pointer(&self) -> Option<Rect> {
        let at = self.over?;
        let holds = |window: &&Rect| {
            window.holds(vde_core::Point {
                x: at.x as i32,
                y: at.y as i32,
            })
        };

        Some(
            self.windows
                .iter()
                .find(holds)
                .copied()
                .unwrap_or(self.whole()),
        )
    }

    fn shown_frame(&self) -> Option<Rect> {
        self.frame.or_else(|| self.under_the_pointer())
    }

    fn reach(&self) -> f32 {
        const REACH: f32 = 9.0;

        REACH * self.drawing.brush.unit
    }

    fn spot(&self, at: At) -> Spot {
        self.frame
            .map_or(Spot::Outside, |frame| spot_of(frame, at, self.reach()))
    }

    fn tell_the_others(&self, message: &Message) {
        for (_, other) in self
            .others
            .lock()
            .iter()
            .filter(|(screen, _)| *screen != self.screen)
        {
            other.send(message.clone());
        }
    }

    fn say(&self, take: Option<Take>, desk: &mut Desk<Message>) {
        self.tell_the_others(&Message::Over);
        let _ = self.says.send(take);

        desk.close();
    }

    fn take(&mut self, how: How, desk: &mut Desk<Message>) {
        self.drawing.settle();

        let area = self.frame.unwrap_or(self.whole());
        let marked = self.drawing.board.as_mut().and_then(|board| {
            board.look_at(area);
            board.can_undo().then(|| board.flat())
        });

        if area.is_empty() {
            return;
        }

        self.say(
            Some(Take {
                screen: self.screen,
                area,
                marked,
                how,
            }),
            desk,
        );
    }

    fn settle_on(&mut self, frame: Rect, desk: &mut Desk<Message>) {
        self.frame = Some(frame);

        if !self.is_adjusted {
            self.take(How::AsUsual, desk);
            return;
        }

        if self.drawing.board.is_none() && !self.is_opening {
            let picture = self.picture.clone();
            let post = desk.post();

            self.is_opening = true;

            thread::spawn(move || post.send(Message::Opened(Arc::new(Opened::of(&picture)))));
        }
    }

    fn begin(&mut self, at: At) {
        let spot = self.spot(at);

        let is_in_the_drawing = spot != Spot::Outside && self.drawing.begin(at);
        let draws = self.drawing.brush.tool != Tool::Select;

        self.held = match (spot, self.frame) {
            _ if is_in_the_drawing => Some(Held::Marks),

            (Spot::Edge(sides), Some(was)) => {
                self.drawing.settle();
                Some(Held::Sizes {
                    sides,
                    from: at,
                    was,
                })
            }

            (Spot::Inside, Some(was)) => Some(Held::Moves { from: at, was }),

            (Spot::Outside, Some(_)) if draws || self.drawing.is_under_way() => {
                self.drawing.settle();
                self.drawing.choose_nothing();
                None
            }

            (_, was) => {
                self.tell_the_others(&Message::Elsewhere);
                Some(Held::Draws { from: at, was })
            }
        };
    }

    fn go(&mut self, at: At, desk: &Desk<Message>) {
        const LEAST: f32 = 4.0;

        let whole = self.picture.size;
        let by = |from: At| {
            (
                (at.x - from.x).round() as i32,
                (at.y - from.y).round() as i32,
            )
        };

        match self.held {
            Some(Held::Draws { from, was }) => {
                let is_large = (at.x - from.x).abs() > LEAST || (at.y - from.y).abs() > LEAST;

                self.frame = if is_large {
                    between(from.rounded(), at.rounded()).shared_with(&self.whole())
                } else {
                    was
                };
            }

            Some(Held::Moves { from, was }) => self.frame = Some(moved(was, by(from), whole)),

            Some(Held::Sizes { sides, from, was }) => {
                self.frame = Some(sized(was, sides, by(from), whole));
            }

            Some(Held::Marks) => {
                self.drawing.go(at, || desk.post().send(Message::Paint));
            }

            None => {}
        }
    }

    fn end(&mut self, desk: &mut Desk<Message>) {
        const AGAIN_WITHIN: Duration = Duration::from_millis(400);

        match self.held.take() {
            Some(Held::Draws { was, .. }) => {
                let frame = match self.frame {
                    Some(frame) => Some(frame),
                    None if was.is_none() => self.under_the_pointer(),
                    None => was,
                };

                if let Some(frame) = frame {
                    self.settle_on(frame, desk);
                }
            }

            Some(Held::Moves { was, .. }) if self.frame == Some(was) => {
                let now = Instant::now();
                let is_again = self
                    .clicked
                    .replace(now)
                    .is_some_and(|before| now.duration_since(before) < AGAIN_WITHIN);

                if is_again {
                    self.take(How::AsUsual, desk);
                }
            }

            Some(Held::Marks) => self.drawing.end(),
            Some(Held::Moves { .. } | Held::Sizes { .. }) | None => {}
        }
    }

    fn step_back(&mut self, desk: &mut Desk<Message>) {
        if self.drawing.is_under_way() {
            self.drawing.cancel();
            self.held = None;
        } else if self.drawing.brush.tool == Tool::Select {
            self.say(None, desk);
        } else {
            self.drawing.pick(Tool::Select);
        }
    }

    fn change_the_frame(&mut self, change: impl FnOnce(Rect, Size) -> Rect) {
        if let Some(frame) = self.frame.filter(|_| self.held.is_none()) {
            self.frame = Some(change(frame, self.picture.size));
        }
    }

    fn has_options(&self) -> bool {
        !matches!(
            self.drawing.options_for(),
            Tool::Select | Tool::Crop | Tool::Pixelate
        )
    }

    fn toolbar(&self) -> Element<Message> {
        let (icon, usual) = match self.afterwards {
            Afterwards::SaveAndCopy => (Icon::Check, "Save and copy"),
            Afterwards::Copy => (Icon::Copy, "Copy"),
            Afterwards::Save => (Icon::Save, "Save"),
            Afterwards::Edit => (Icon::Pencil, "Open in the editor"),
        };

        let mut all: Vec<Element<Message>> = self
            .tools
            .iter()
            .map(|tool| {
                tools::button(
                    *tool,
                    self.drawing.brush.tool == *tool,
                    Message::Pick(*tool),
                )
            })
            .collect();

        if !all.is_empty() {
            all.push(Element::Fence(0.5));
            all.extend(tools::undo_and_redo(
                &self.drawing,
                Message::Undo,
                Message::Redo,
            ));
            all.push(Element::Fence(0.5));
        }

        if self.afterwards != Afterwards::Copy {
            all.push(
                Element::icon(Icon::Copy, Some(Message::Take(How::Copy))).told("Copy (Ctrl+C)"),
            );
        }

        if self.afterwards != Afterwards::Save {
            all.push(
                Element::icon(Icon::Save, Some(Message::Take(How::Save))).told("Save (Ctrl+S)"),
            );
        }

        all.extend([
            Element::icon(Icon::SaveAs, Some(Message::Take(How::SaveAs)))
                .told("Save as (Ctrl+Shift+S)"),
            Element::icon(Icon::Close, Some(Message::Leave)).told("Take nothing"),
            Element::Button(Button {
                text: usual.to_owned(),
                icon: Some(icon),
                is_main: true,
                means: Some(Message::Take(How::AsUsual)),
            })
            .told("Enter"),
        ]);

        let bar = Element::row(all);

        if !self.has_options() {
            return bar;
        }

        let brush = self.drawing.brush_for_options();
        let mut options = tools::options(&brush, Message::Turn);

        if self.drawing.has_chosen() {
            options.push(Element::icon(Icon::Trash, Some(Message::Erase)).told("Remove (Delete)"));
        }

        Element::column(vec![bar, Element::row(options)])
    }

    fn afloat(&self) -> Vec<Afloat<Message>> {
        let Some(frame) = self
            .frame
            .filter(|_| self.is_adjusted && !self.is_being_framed())
        else {
            return Vec::new();
        };
        let size = self.picture.size;
        let kept_free = if self.has_options() { 0.0 } else { OPTIONS };

        vec![Afloat {
            place: Rc::new(move |screen, (width, height), measure| {
                place_of_the_bar(
                    on_the_screen(frame, size, screen),
                    screen,
                    (width, height),
                    measure.of(kept_free),
                    measure,
                )
            }),
            inner: self.toolbar(),
        }]
    }

    const fn is_being_framed(&self) -> bool {
        matches!(
            self.held,
            Some(Held::Draws { .. } | Held::Moves { .. } | Held::Sizes { .. })
        )
    }

    fn drawn(&self) -> Element<Message> {
        const DIM: f32 = 0.55;

        let picture = self.picture.clone();
        let size = picture.size;
        let frame = self.shown_frame();
        let is_framed = self.frame.is_some();
        let has_handles = self.frame.is_some() && self.is_adjusted;
        let marked = self
            .drawing
            .board
            .as_ref()
            .map(|board| board.marked())
            .unwrap_or_default();
        let shown = self.drawing.shown();
        let whole = self.whole();

        Element::Drawn(Drawn {
            wide: None,
            tall: 0.0,
            draw: Rc::new(move |screen, on| {
                on.picture(screen, &picture);

                for (area, tile) in &marked {
                    on.picture(on_the_screen(*area, size, screen), tile);
                }

                let Some(frame) = frame else {
                    on.faded(screen, Rgb::new(0, 0, 0), DIM, 0.0);
                    return;
                };
                let part = on_the_screen(frame, size, screen);

                draw_what_is_left_out(screen, part, DIM, on);

                let scene = Scene {
                    picture: whole,
                    on_the_screen: screen,
                };

                outline::draw(&shown, scene, on);

                if has_handles {
                    draw_the_handles(part, on);
                }

                if is_framed {
                    let told = format!("{} × {}", frame.size.width, frame.size.height);

                    draw_the_label(part, screen, on, &told);
                } else {
                    draw_a_hint(
                        screen,
                        on,
                        "Drag over a part or click a window. Enter takes the whole screen, Escape nothing",
                    );
                }
            }),
        })
        .stroked(Message::Stroke)
    }
}

impl App for Taker {
    type Message = Message;

    fn title(&self) -> String {
        "A picture of the screen".to_owned()
    }

    fn place(&self) -> Place {
        Place::Cover
    }

    fn pointer(&self) -> &'static str {
        match (self.held, self.over) {
            (Some(Held::Moves { .. }), _) => "grabbing",
            (Some(Held::Sizes { sides, .. }), _) => sides.shape(),
            (Some(_), _) | (None, None) => "crosshair",

            (None, Some(at)) => match self.spot(at) {
                Spot::Inside if let Some(shape) = self.drawing.pointer(at) => shape,
                Spot::Edge(sides) => self.drawing.pointer(at).unwrap_or(sides.shape()),
                Spot::Inside if self.drawing.brush.tool == Tool::Select => "grab",
                Spot::Outside if self.drawing.brush.tool != Tool::Select => "default",
                Spot::Inside | Spot::Outside => "crosshair",
            },
        }
    }

    fn begin(&mut self, desk: &mut Desk<Message>) {
        self.others.lock().push((self.screen, desk.post()));
    }

    fn view(&self) -> Element<Message> {
        let whole = self.whole();
        let scene = move |on_the_screen| Scene {
            picture: whole,
            on_the_screen,
        };

        outline::typed_on(
            &self.drawing,
            self.drawn(),
            scene,
            Message::Typed,
            Message::Written,
        )
        .under(self.afloat())
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Stroke(Stroke::Over { across, down }) => {
                self.over = Some(self.at(across, down));
            }

            Message::Stroke(Stroke::Begins { across, down }) => {
                let at = self.at(across, down);

                self.over = Some(at);
                self.begin(at);
            }

            Message::Stroke(Stroke::Goes { across, down }) => {
                let at = self.at(across, down);

                self.over = Some(at);
                self.go(at, desk);
            }

            Message::Stroke(Stroke::Ends) => self.end(desk),

            Message::Opened(opened) => {
                self.is_opening = false;
                self.drawing.take(&opened);
            }

            Message::Elsewhere => {
                self.drawing.settle();
                self.frame = None;
                self.over = None;
                self.held = None;
                self.drawing.pick(Tool::Select);
            }

            Message::Over => desk.close(),

            Message::Pick(tool) => {
                let tool = if self.drawing.brush.tool == tool {
                    Tool::Select
                } else {
                    tool
                };

                self.drawing.pick(tool);
            }

            Message::Turn(turn) => {
                self.drawing.change_the_brush(|brush| turn.make(brush));
                tools::remember(self.drawing.brush);
            }

            Message::Paint => self.drawing.paint(),
            Message::Erase => self.drawing.erase(),
            Message::Typed(Written { field, composing }) => self.drawing.write(field, composing),
            Message::Written => self.drawing.settle(),
            Message::Undo => self.drawing.undo(),
            Message::Redo => self.drawing.redo(),

            Message::Whole => {
                self.tell_the_others(&Message::Elsewhere);
                self.settle_on(self.whole(), desk);
            }

            Message::Move(across, down) => {
                self.change_the_frame(|frame, whole| moved(frame, (across, down), whole));
            }

            Message::Size(across, down) => {
                const FAR_SIDES: Sides = Sides {
                    left: false,
                    top: false,
                    right: true,
                    bottom: true,
                };

                self.change_the_frame(|frame, whole| {
                    let across = across.max(1 - frame.size.width);
                    let down = down.max(1 - frame.size.height);

                    sized(frame, FAR_SIDES, (across, down), whole)
                });
            }

            Message::Take(how) => self.take(how, desk),
            Message::Leave => self.say(None, desk),
            Message::StepBack => self.step_back(desk),
        }
    }

    fn asked_to_close(&mut self, desk: &mut Desk<Message>) {
        self.say(None, desk);
    }

    fn commands(&self) -> Vec<Command<Message>> {
        const WAYS: [(Key, Icon, &str, (i32, i32)); 4] = [
            (Key::Left, Icon::Left, "to the left", (-1, 0)),
            (Key::Right, Icon::Right, "to the right", (1, 0)),
            (Key::Up, Icon::Up, "up", (0, -1)),
            (Key::Down, Icon::Down, "down", (0, 1)),
        ];
        const FAR: i32 = 10;

        let plain = |key| Chord::new(Modifiers::NONE, key);
        let control = |key| Chord::new(Modifiers::CONTROL, key);
        let both = |key| Chord::new(Modifiers::CONTROL | Modifiers::SHIFT, key);
        let new = Command::new;
        let mut commands = vec![
            new(Icon::Close, "Back, or take nothing", Message::StepBack).on(plain(Key::Escape)),
            new(Icon::Check, "Take it", Message::Take(How::AsUsual)).on(plain(Key::Enter)),
        ];

        if !self.is_adjusted {
            return commands;
        }

        commands.extend([
            new(Icon::Copy, "Copy", Message::Take(How::Copy)).on(control(Key::Letter('c'))),
            new(Icon::Save, "Save", Message::Take(How::Save)).on(control(Key::Letter('s'))),
            new(Icon::SaveAs, "Save as", Message::Take(How::SaveAs)).on(both(Key::Letter('s'))),
            new(Icon::Maximize, "The whole screen", Message::Whole).on(control(Key::Letter('a'))),
            new(Icon::Undo, "Undo", Message::Undo).on(control(Key::Letter('z'))),
            new(Icon::Redo, "Redo", Message::Redo).on(both(Key::Letter('z'))),
        ]);

        if self.drawing.has_chosen() {
            commands.extend([
                new(Icon::Trash, "Remove what is chosen", Message::Erase).on(plain(Key::Delete)),
                new(Icon::Trash, "Remove it", Message::Erase).on(plain(Key::Backspace)),
            ]);
        }

        if self.drawing.writing.is_some() {
            return commands;
        }

        for (key, icon, way, (across, down)) in WAYS {
            commands.extend([
                Command::new(icon, format!("Move {way}"), Message::Move(across, down))
                    .on(plain(key)),
                Command::new(
                    icon,
                    format!("Move far {way}"),
                    Message::Move(across * FAR, down * FAR),
                )
                .on(Chord::new(Modifiers::SHIFT, key)),
                Command::new(
                    icon,
                    format!("Move the far corner {way}"),
                    Message::Size(across, down),
                )
                .on(control(key)),
            ]);
        }

        commands
    }
}

fn on_the_screen(area: Rect, picture: Size, screen: widgets::Rect) -> widgets::Rect {
    let across =
        |at: i32| (screen.x + at as f32 * screen.width / picture.width.max(1) as f32).round();
    let down =
        |at: i32| (screen.y + at as f32 * screen.height / picture.height.max(1) as f32).round();
    let (left, top) = (across(area.origin.x), down(area.origin.y));

    widgets::Rect::new(
        left,
        top,
        across(area.right()) - left,
        down(area.bottom()) - top,
    )
}

fn place_of_the_bar(
    part: widgets::Rect,
    screen: widgets::Rect,
    (width, height): (f32, f32),
    kept_free: f32,
    measure: &Measure,
) -> (f32, f32) {
    let away = measure.of(BESIDE_THE_FRAME);
    let label = measure.of(LABEL + LABEL_AWAY);
    let left = (part.x + (part.width - width) / 2.0).clamp(
        screen.x + away,
        (screen.right() - away - width).max(screen.x + away),
    );
    let below = part.bottom() + away;
    let above = part.y - label - away - height;

    let top = if below + height + kept_free + away <= screen.bottom() {
        below
    } else if above >= screen.y + away {
        above
    } else {
        part.bottom().min(screen.bottom()) - away - height - kept_free
    };

    (left, top)
}

fn draw_what_is_left_out(
    screen: widgets::Rect,
    part: widgets::Rect,
    dim: f32,
    on: &mut widgets::Sketch<'_>,
) {
    let accent = on.wear.accent;
    let width = on.of(2.0).max(1.0).round();

    for left_out in [
        widgets::Rect::new(screen.x, screen.y, screen.width, part.y - screen.y),
        widgets::Rect::new(
            screen.x,
            part.bottom(),
            screen.width,
            screen.bottom() - part.bottom(),
        ),
        widgets::Rect::new(screen.x, part.y, part.x - screen.x, part.height),
        widgets::Rect::new(
            part.right(),
            part.y,
            screen.right() - part.right(),
            part.height,
        ),
    ] {
        if left_out.width > 0.0 && left_out.height > 0.0 {
            on.faded(left_out, Rgb::new(0, 0, 0), dim, 0.0);
        }
    }

    on.border(part.inset(-width), accent, 0.0, width);
}

fn draw_the_handles(part: widgets::Rect, on: &mut widgets::Sketch<'_>) {
    const SIDE: f32 = 11.0;
    const LEAST_FOR_THE_MIDDLE: f32 = 40.0;

    let side = on.of(SIDE).round();
    let (accent, ground) = (on.wear.accent, on.wear.ground);
    let ring = on.of(2.0).max(1.0);
    let middles = [
        (part.x + part.width / 2.0, part.width, true),
        (part.y + part.height / 2.0, part.height, false),
    ];
    let mut at = vec![
        (part.x, part.y),
        (part.right(), part.y),
        (part.x, part.bottom()),
        (part.right(), part.bottom()),
    ];

    for (middle, length, is_across) in middles {
        if length < on.of(LEAST_FOR_THE_MIDDLE) {
            continue;
        }

        at.extend(if is_across {
            [(middle, part.y), (middle, part.bottom())]
        } else {
            [(part.x, middle), (part.right(), middle)]
        });
    }

    for (x, y) in at {
        let handle = widgets::Rect::new(
            (x - side / 2.0).round(),
            (y - side / 2.0).round(),
            side,
            side,
        );

        on.fill(handle, ground, side / 2.0);
        on.fill(handle.inset(ring), accent, (side - 2.0 * ring) / 2.0);
    }
}

fn draw_the_label(
    part: widgets::Rect,
    screen: widgets::Rect,
    on: &mut widgets::Sketch<'_>,
    text: &str,
) {
    let (width, height) = (on.measure.width_of(text) + on.of(24.0), on.of(LABEL));
    let away = on.of(LABEL_AWAY);
    let above = part.y - height - away;

    let (left, top) = if above >= screen.y + away {
        (part.x, above)
    } else {
        (part.x + away, part.y.max(screen.y) + away)
    };
    let at = widgets::Rect::new(
        left.clamp(screen.x, (screen.right() - width).max(screen.x))
            .round(),
        top.round(),
        width.ceil(),
        height,
    );

    draw_a_pill(at, on, text);
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        mpsc::{Receiver, channel},
    };

    use vde_core::{Rect, Size};
    use vde_toolkit::{
        App, Desk, Stroke,
        config::Pictures,
        widgets::{self, Measure},
    };

    use super::{How, Message, Others, Take, Taker, place_of_the_bar};
    use crate::{board::tests::striped, drawing::Opened, marks::Tool, part::Share};

    const SIZE: Size = Size {
        width: 400,
        height: 200,
    };
    const WINDOW: Rect = Rect::new(100, 50, 200, 100);

    fn taker(pictures: &Pictures) -> (Taker, Receiver<Option<Take>>) {
        let (says, said) = channel();
        let window = Share {
            left: 0.25,
            top: 0.25,
            right: 0.75,
            bottom: 0.75,
        };
        let picture = striped(SIZE).into();

        (
            Taker::over((1, picture), &[window], pictures, says, Others::default()),
            said,
        )
    }

    fn told(taker: &mut Taker, messages: impl IntoIterator<Item = Message>) {
        let mut desk = Desk::default();

        for message in messages {
            taker.update(message, &mut desk);
        }
    }

    fn dragged(taker: &mut Taker, from: (f32, f32), to: (f32, f32)) {
        let share = |(x, y): (f32, f32)| (x / SIZE.width as f32, y / SIZE.height as f32);
        let ((across, down), (to_across, to_down)) = (share(from), share(to));

        told(
            taker,
            [
                Stroke::Begins { across, down },
                Stroke::Goes {
                    across: to_across,
                    down: to_down,
                },
                Stroke::Ends,
            ]
            .map(Message::Stroke),
        );
    }

    #[test]
    fn what_is_dragged_over_stays_until_it_is_taken_and_can_be_moved_and_sized() {
        let (mut taker, said) = taker(&Pictures::default());

        dragged(&mut taker, (20.0, 20.0), (120.0, 80.0));

        assert_eq!(taker.frame, Some(Rect::new(20, 20, 100, 60)));

        dragged(&mut taker, (70.0, 50.0), (80.0, 60.0));

        assert_eq!(taker.frame, Some(Rect::new(30, 30, 100, 60)));

        dragged(&mut taker, (130.0, 90.0), (150.0, 100.0));

        assert_eq!(taker.frame, Some(Rect::new(30, 30, 120, 70)));

        told(&mut taker, [Message::Move(-1, 0), Message::Size(1, 0)]);

        assert_eq!(taker.frame, Some(Rect::new(29, 30, 121, 70)));
        assert!(said.try_recv().is_err());

        told(&mut taker, [Message::Take(How::AsUsual)]);

        let take = said.try_recv().unwrap().unwrap();

        assert_eq!((take.screen, take.area), (1, Rect::new(29, 30, 121, 70)));
        assert!(take.marked.is_none());
    }

    #[test]
    fn a_click_takes_the_window_and_one_beside_what_was_chosen_changes_nothing() {
        let (mut taker, _said) = taker(&Pictures::default());

        dragged(&mut taker, (150.0, 100.0), (151.0, 100.0));

        assert_eq!(taker.frame, Some(WINDOW));

        dragged(&mut taker, (10.0, 10.0), (11.0, 10.0));

        assert_eq!(taker.frame, Some(WINDOW));

        told(&mut taker, [Message::Elsewhere]);

        assert_eq!(taker.frame, None);

        dragged(&mut taker, (10.0, 10.0), (10.0, 10.0));

        assert_eq!(taker.frame, Some(Rect::new(0, 0, 400, 200)));
    }

    #[test]
    fn it_is_taken_at_once_by_who_wants_it_so() {
        let (mut taker, said) = taker(&Pictures {
            is_adjusted: false,
            ..Pictures::default()
        });

        dragged(&mut taker, (20.0, 20.0), (120.0, 80.0));

        assert_eq!(
            said.try_recv().unwrap().unwrap().area,
            Rect::new(20, 20, 100, 60)
        );
    }

    #[test]
    fn what_is_marked_is_in_the_picture_and_escape_goes_back_step_by_step() {
        let (mut taker, said) = taker(&Pictures::default());

        dragged(&mut taker, (20.0, 20.0), (220.0, 120.0));
        told(
            &mut taker,
            [
                Message::Opened(Arc::new(Opened::of(&striped(SIZE)))),
                Message::Pick(Tool::Line),
            ],
        );
        dragged(&mut taker, (40.0, 60.0), (200.0, 60.0));

        assert_eq!(taker.frame, Some(Rect::new(20, 20, 200, 100)));

        told(&mut taker, [Message::StepBack]);

        assert!(said.try_recv().is_err());

        told(&mut taker, [Message::StepBack]);

        assert_eq!(taker.drawing.brush.tool, Tool::Select);
        assert!(said.try_recv().is_err());

        told(&mut taker, [Message::Take(How::Copy)]);

        let take = said.try_recv().unwrap().unwrap();
        let pixels = take.marked.unwrap().pixels();
        let middle = (40 * 200 + 100) * 4;

        assert_eq!(take.how, How::Copy);
        assert_eq!(pixels.size, take.area.size);
        assert_eq!(pixels.bytes[middle..middle + 3], [0x24, 0x1b, 0xe0]);

        told(&mut taker, [Message::StepBack]);

        assert!(said.try_recv().unwrap().is_none());
    }

    #[test]
    fn the_bar_lies_below_above_or_within_what_is_chosen_and_never_off_the_screen() {
        let measure = Measure::like(1.0, 8.0, 17.0);
        let screen = widgets::Rect::new(0.0, 0.0, 1000.0, 600.0);
        let at = |x, y, width, height| {
            place_of_the_bar(
                widgets::Rect::new(x, y, width, height),
                screen,
                (400.0, 50.0),
                20.0,
                &measure,
            )
        };

        assert_eq!(at(300.0, 100.0, 400.0, 200.0), (300.0, 312.0));
        assert_eq!(at(300.0, 300.0, 400.0, 290.0), (300.0, 204.0));
        assert_eq!(at(0.0, 0.0, 1000.0, 600.0), (300.0, 518.0));
        assert_eq!(at(0.0, 100.0, 50.0, 50.0), (12.0, 162.0));
    }
}
