use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    thread,
};

use parking_lot::Mutex;
use vde_core::{Chord, Key, Modifiers, Pixels, Rect, Rgb, Size};
use vde_toolkit::{
    App, Button, Canvas, Command, Desk, Element, Frame, Pen, Setting, Stroke, Tone, Typing,
    render::Fonts,
    theme::{Accent, Appearance},
    widgets::{Icon, Question},
};
use vde_work::{Asked, Choosing, Chosen, Rule, Sort, Wanted, answered_by, name_of};

use crate::{
    board::{Board, tiled},
    error::{Error, Result},
    kept,
    marks::{At, Brush, Thickness, Tool, between},
};

const RED: Rgb = Rgb::new(0xe0, 0x1b, 0x24);

#[derive(Clone)]
pub struct Opened {
    size: Size,
    tiles: Vec<Arc<Pixels>>,
    fonts: Arc<Mutex<Fonts>>,
}

#[derive(Clone)]
pub enum Message {
    Opened(Arc<Result<Opened>>),
    Pick(Tool),
    Colour(Rgb),
    Thick(Thickness),
    Stroke(Stroke),
    Paint,
    Typed(String),
    Written,
    Cancel,
    Undo,
    Redo,
    Copy,
    Copied(Option<Arc<Error>>),
    Dropped(Arc<Error>),
    Save,
    SaveAs,
    Chosen(Arc<Result<Option<PathBuf>>>),
    Saved {
        number: u64,
        kept: Arc<Result<PathBuf>>,
    },
    Discard,
}

#[derive(Debug, PartialEq, Eq)]
enum Closing {
    Now,
    AsksFirst,
    OnceDone,
}

struct Writing {
    at: At,
    text: String,
    turn: u32,
    width: f32,
    height: f32,
}

pub struct Editor {
    path: PathBuf,
    board: Option<Board>,
    fonts: Option<Arc<Mutex<Fonts>>>,
    failed: Option<String>,
    brush: Brush,
    points: Vec<At>,
    awaits_paint: bool,
    writing: Option<Writing>,
    turns: u32,
    is_saving: bool,
    copies: u32,
    is_asking_where: bool,
    closes_once_done: bool,
    asked: Asked,
}

impl Editor {
    pub fn of(path: PathBuf) -> Self {
        Self {
            path,
            board: None,
            fonts: None,
            failed: None,
            brush: Brush {
                tool: Tool::default(),
                colour: RED,
                thickness: Thickness::default(),
                unit: 1.0,
            },
            points: Vec::new(),
            awaits_paint: false,
            writing: None,
            turns: 0,
            is_saving: false,
            copies: 0,
            is_asking_where: false,
            closes_once_done: false,
            asked: Asked::default(),
        }
    }

    fn take(&mut self, opened: &Result<Opened>) {
        const UNIT_AT: f32 = 1920.0;

        match opened {
            Ok(opened) => {
                let longest = opened.size.width.max(opened.size.height) as f32;

                self.brush.unit = (longest / UNIT_AT).clamp(1.0, 4.0);
                self.board = Some(Board::new(opened.size, opened.tiles.clone()));
                self.fonts = Some(Arc::clone(&opened.fonts));
            }

            Err(error) => self.failed = Some(error.to_string()),
        }
    }

    fn at(&self, across: f32, down: f32) -> Option<At> {
        let Rect { origin, size } = self.board.as_ref()?.crop();

        Some(At::new(
            origin.x as f32 + across * size.width as f32,
            origin.y as f32 + down * size.height as f32,
        ))
    }

    fn stroke(&mut self, stroke: Stroke, desk: &mut Desk<Message>) {
        match stroke {
            Stroke::Over { .. } => {}

            Stroke::Begins { across, down } => {
                self.settle();

                let Some(at) = self.at(across, down) else {
                    return;
                };

                if self.brush.tool == Tool::Text {
                    self.turns += 1;
                    self.writing = Some(Writing {
                        at,
                        text: String::new(),
                        turn: self.turns,
                        width: 0.0,
                        height: 0.0,
                    });
                    self.write_anew();
                } else {
                    self.points = vec![at];
                    self.paint();
                }
            }

            Stroke::Goes { across, down } => {
                let (Some(at), Some(&last)) = (self.at(across, down), self.points.last()) else {
                    return;
                };

                match self.brush.tool {
                    Tool::Pen | Tool::Highlighter => {
                        if last.distance(at) < 1.0 {
                            return;
                        }
                    }

                    Tool::Number => self.points.clear(),
                    _ => self.points.truncate(1),
                }

                self.points.push(at);

                if !self.awaits_paint {
                    self.awaits_paint = desk.post().send(Message::Paint);
                }
            }

            Stroke::Ends => self.settle_the_drag(),
        }
    }

    fn paint(&mut self) {
        self.awaits_paint = false;

        let (Some(board), Some(fonts), Some(&first)) =
            (&mut self.board, &self.fonts, self.points.first())
        else {
            return;
        };

        let mark = match self.brush.tool {
            Tool::Crop => return,
            Tool::Number => Some(self.brush.numbered(
                &mut fonts.lock(),
                first,
                board.next_number(),
            )),
            _ => self.brush.along(&self.points),
        };

        match mark {
            Some(mark) => board.draw(mark),
            None => board.drop_the_draft(),
        }
    }

    fn settle_the_drag(&mut self) {
        const LEAST_CROP: i32 = 4;

        if self.points.is_empty() {
            return;
        }

        if self.brush.tool == Tool::Crop {
            let area = self.cut_out();

            if let (Some(board), Some(area)) = (&mut self.board, area)
                && area.size.width >= LEAST_CROP
                && area.size.height >= LEAST_CROP
            {
                board.crop_to(area);
            }
        } else {
            self.paint();

            if let Some(board) = &mut self.board {
                board.commit();
            }
        }

        self.points.clear();
    }

    fn settle(&mut self) {
        self.settle_the_drag();

        if self.writing.take().is_some()
            && let Some(board) = &mut self.board
        {
            board.commit();
        }
    }

    fn cut_out(&self) -> Option<Rect> {
        let whole = |at: &At| At::new(at.x.round(), at.y.round());

        Some(between(
            whole(self.points.first()?),
            whole(self.points.last()?),
        ))
    }

    fn write_anew(&mut self) {
        let (Some(board), Some(fonts), Some(writing)) =
            (&mut self.board, &self.fonts, &mut self.writing)
        else {
            return;
        };

        let written = self
            .brush
            .written(&mut fonts.lock(), writing.at, &writing.text);

        writing.width = if writing.text.is_empty() {
            0.0
        } else {
            written.width
        };
        writing.height = written.height;

        if writing.text.is_empty() {
            board.drop_the_draft();
        } else {
            board.draw(written.mark);
        }
    }

    fn brush_changed(&mut self) {
        if let Some(writing) = &mut self.writing {
            self.turns += 1;
            writing.turn = self.turns;
            self.write_anew();
        }
    }

    fn cancel(&mut self) {
        self.writing = None;
        self.points.clear();

        if let Some(board) = &mut self.board {
            board.drop_the_draft();
        }
    }

    fn save(&mut self, desk: &mut Desk<Message>) {
        self.settle();

        let Some(board) = &self.board else {
            return;
        };

        if !kept::is_a_png(&self.path) {
            self.ask_where(desk);
        } else if !board.is_unsaved() {
            desk.say("Nothing new to save");
        } else {
            self.keep(self.path.clone(), desk);
        }
    }

    fn keep(&mut self, path: PathBuf, desk: &mut Desk<Message>) {
        if self.is_saving {
            desk.say("Still saving, try again in a moment");
            return;
        }

        let Some(board) = &self.board else {
            return;
        };
        let (flat, number) = (board.flat(), board.stands_at());
        let post = desk.post();

        self.is_saving = true;

        thread::spawn(move || {
            let kept = Arc::new(kept::saved(&flat.pixels(), &path));

            post.send(Message::Saved { number, kept });
        });
    }

    fn ask_where(&mut self, desk: &mut Desk<Message>) {
        if self.board.is_none() || self.is_asking_where {
            return;
        }

        let choosing = self.choosing();
        let asked = self.asked.clone();
        let post = desk.post();

        self.is_asking_where = true;

        thread::spawn(move || {
            post.send(Message::Chosen(Arc::new(chosen(&choosing, &asked))));
        });
    }

    fn choosing(&self) -> Choosing {
        let name = Path::new(&name_of(&self.path))
            .with_extension("png")
            .display()
            .to_string();

        Choosing {
            title: "Save the picture as".to_owned(),
            accept: Some("Save".to_owned()),
            wanted: Wanted::ANewFile { name },
            folder: self.path.parent().map(Path::to_path_buf),
            sorts: vec![Sort {
                name: "PNG pictures".to_owned(),
                rules: vec![Rule::Named("*.png".to_owned())],
            }],
            ..Choosing::default()
        }
    }

    fn copy(&mut self, desk: &mut Desk<Message>) {
        self.settle();

        let Some(board) = &self.board else {
            return;
        };
        let flat = board.flat();
        let post = desk.post();

        self.copies += 1;

        thread::spawn(move || match kept::held(&flat.pixels()) {
            Ok(holder) => {
                post.send(Message::Copied(None));

                if let Err(error) = kept::waited_for(holder) {
                    post.send(Message::Dropped(Arc::new(error)));
                }
            }

            Err(error) => {
                post.send(Message::Copied(Some(Arc::new(error))));
            }
        });
    }

    fn closing(&self) -> Closing {
        let has_text = self
            .writing
            .as_ref()
            .is_some_and(|writing| !writing.text.is_empty());

        if self.is_saving || self.copies > 0 {
            Closing::OnceDone
        } else if has_text || self.board.as_ref().is_some_and(Board::is_unsaved) {
            Closing::AsksFirst
        } else {
            Closing::Now
        }
    }

    fn close_if_it_was_waiting(&mut self, desk: &mut Desk<Message>) {
        if std::mem::take(&mut self.closes_once_done) {
            self.asked_to_close(desk);
        }
    }

    fn leave(&self, desk: &mut Desk<Message>) {
        self.asked.stop();
        desk.close();
    }

    fn toolbar(&self) -> Element<Message> {
        const TOOLS: [(Tool, Icon, &str); 10] = [
            (Tool::Crop, Icon::Crop, "Crop"),
            (Tool::Pen, Icon::Pencil, "Pen"),
            (Tool::Highlighter, Icon::Marker, "Highlighter"),
            (Tool::Line, Icon::Segment, "Line"),
            (Tool::Arrow, Icon::Arrow, "Arrow"),
            (Tool::Box, Icon::Maximize, "Box"),
            (Tool::Ellipse, Icon::Ellipse, "Ellipse"),
            (Tool::Text, Icon::Font, "Text"),
            (Tool::Number, Icon::Numbered, "Numbered dot"),
            (Tool::Pixelate, Icon::Grid, "Pixelate"),
        ];

        let chosen = |(tool, icon, name): (Tool, Icon, &str)| {
            Element::Button(Button {
                text: String::new(),
                icon: Some(icon),
                is_main: self.brush.tool == tool,
                means: Some(Message::Pick(tool)),
            })
            .told(name)
        };
        let board = self.board.as_ref();
        let can = |is_it: bool, means: Message| is_it.then_some(means);
        let is_open = board.is_some();

        let mut all: Vec<Element<Message>> = TOOLS.into_iter().map(chosen).collect();

        all.extend([
            Element::Spread,
            Element::icon(
                Icon::Undo,
                can(board.is_some_and(Board::can_undo), Message::Undo),
            )
            .told("Undo (Ctrl+Z)"),
            Element::icon(
                Icon::Redo,
                can(board.is_some_and(Board::can_redo), Message::Redo),
            )
            .told("Redo (Ctrl+Shift+Z)"),
            Element::Fence(0.5),
            Element::icon(Icon::Copy, can(is_open, Message::Copy)).told("Copy (Ctrl+C)"),
            Element::icon(Icon::Save, can(is_open, Message::Save)).told("Save (Ctrl+S)"),
            Element::icon(Icon::SaveAs, can(is_open, Message::SaveAs))
                .told("Save as (Ctrl+Shift+S)"),
        ]);

        Element::row(all)
    }

    fn footer(&self) -> Element<Message> {
        let colours = colours();
        let setting = |control| Element::setting("", "", control, None);
        let thick = |name: &str, thickness| (name.to_owned(), Message::Thick(thickness));

        let mut all = vec![
            setting(Setting::Colours {
                chosen: colours
                    .iter()
                    .position(|colour| *colour == self.brush.colour),
                options: colours
                    .into_iter()
                    .map(|colour| (colour, Message::Colour(colour)))
                    .collect(),
            }),
            setting(Setting::Choice {
                options: vec![
                    thick("Thin", Thickness::Thin),
                    thick("Medium", Thickness::Medium),
                    thick("Thick", Thickness::Thick),
                ],
                chosen: Some(match self.brush.thickness {
                    Thickness::Thin => 0,
                    Thickness::Medium => 1,
                    Thickness::Thick => 2,
                }),
            }),
        ];

        match &self.writing {
            Some(writing) => all.push(Element::Typing(Typing {
                key: format!("text-{}", writing.turn),
                text: writing.text.clone(),
                unless_typed: "Type, then press Enter".to_owned(),
                icon: Some(Icon::Font),
                takes_the_keys: true,
                is_wide: true,
                selects: None,
                typed: Rc::new(Message::Typed),
                entered: Some(Message::Written),
            })),

            None => all.push(Element::Spread),
        }

        if let Some(board) = self.board.as_ref().filter(|_| self.writing.is_none()) {
            let Size { width, height } = board.crop().size;

            all.push(Element::toned(format!("{width} × {height}"), Tone::Faint));
        }

        Element::row(all)
    }

    fn over(&self) -> Option<Pen> {
        let crop = self.board.as_ref()?.crop();
        let cut = (self.brush.tool == Tool::Crop)
            .then(|| self.cut_out())
            .flatten();
        let caret = self.writing.as_ref().map(|writing| {
            (
                At::new(writing.at.x + writing.width, writing.at.y),
                writing.height,
                self.brush.colour,
            )
        });

        Some(Rc::new(move |picture, on| {
            let across = |x: f32| {
                picture.x
                    + (x - crop.origin.x as f32) * picture.width / crop.size.width.max(1) as f32
            };
            let down = |y: f32| {
                picture.y
                    + (y - crop.origin.y as f32) * picture.height / crop.size.height.max(1) as f32
            };

            if let Some(area) = cut {
                const DIM: f32 = 0.55;
                const BLACK: Rgb = Rgb::new(0, 0, 0);

                let left = across(area.origin.x as f32).round();
                let top = down(area.origin.y as f32).round();
                let right = across(area.right() as f32).round();
                let bottom = down(area.bottom() as f32).round();

                let part = vde_toolkit::widgets::Rect::new(left, top, right - left, bottom - top);

                for left_out in [
                    (picture.x, picture.y, picture.width, part.y - picture.y),
                    (
                        picture.x,
                        part.bottom(),
                        picture.width,
                        picture.bottom() - part.bottom(),
                    ),
                    (picture.x, part.y, part.x - picture.x, part.height),
                    (
                        part.right(),
                        part.y,
                        picture.right() - part.right(),
                        part.height,
                    ),
                ] {
                    let (x, y, width, height) = left_out;

                    if width > 0.0 && height > 0.0 {
                        let rect = vde_toolkit::widgets::Rect::new(x, y, width, height);

                        on.faded(rect, BLACK, DIM, 0.0);
                    }
                }

                let (accent, width) = (on.wear.accent, on.of(2.0).max(1.0));

                on.border(part, accent, 0.0, width);
            }

            if let Some((at, height, colour)) = caret {
                let tall = height * picture.width / crop.size.width.max(1) as f32;
                let rect = vde_toolkit::widgets::Rect::new(
                    across(at.x).round(),
                    (down(at.y) - tall / 2.0).round(),
                    on.of(2.0).max(1.0),
                    tall.round(),
                );

                on.fill(rect, colour, 0.0);
            }
        }))
    }

    fn body(&self) -> Element<Message> {
        const AROUND: f32 = 14.0;

        if let Some(board) = &self.board {
            let canvas = Canvas {
                key: "picture".to_owned(),
                size: board.crop().size,
                tall: 0.0,
                pieces: board.pieces().into(),
                over: self.over(),
                stroked: Rc::new(Message::Stroke),
            };

            return Element::around(AROUND, AROUND, Element::Canvas(canvas));
        }

        let told = match &self.failed {
            Some(why) => Element::toned(why.clone(), Tone::Danger),
            None => Element::toned("Opening the picture…", Tone::Faint),
        };

        Element::column(vec![
            Element::Spread,
            Element::middle(told),
            Element::Spread,
        ])
    }
}

impl App for Editor {
    type Message = Message;

    fn title(&self) -> String {
        let name = name_of(&self.path);

        if self.closing() == Closing::AsksFirst {
            format!("{name} (not saved)")
        } else {
            name
        }
    }

    fn size(&self) -> Size {
        Size {
            width: 1100,
            height: 760,
        }
    }

    fn least_size(&self) -> Size {
        Size {
            width: 760,
            height: 420,
        }
    }

    fn view(&self) -> Element<Message> {
        Element::framed(Frame {
            aside: None,
            head: Some(self.toolbar()),
            body: self.body(),
            foot: Some(self.footer()),
        })
    }

    fn begin(&mut self, desk: &mut Desk<Message>) {
        let path = self.path.clone();
        let post = desk.post();

        thread::spawn(move || post.send(Message::Opened(Arc::new(opened(&path)))));
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Opened(opened) => self.take(&opened),

            Message::Pick(tool) => {
                self.settle();
                self.brush.tool = tool;
            }

            Message::Colour(colour) => {
                self.brush.colour = colour;
                self.brush_changed();
            }

            Message::Thick(thickness) => {
                self.brush.thickness = thickness;
                self.brush_changed();
            }

            Message::Stroke(stroke) => self.stroke(stroke, desk),
            Message::Paint => self.paint(),

            Message::Typed(text) => {
                if let Some(writing) = &mut self.writing {
                    writing.text = text;
                    self.write_anew();
                }
            }

            Message::Written => self.settle(),
            Message::Cancel => self.cancel(),

            Message::Undo => {
                self.settle();

                if let Some(board) = &mut self.board {
                    board.undo();
                }
            }

            Message::Redo => {
                self.settle();

                if let Some(board) = &mut self.board {
                    board.redo();
                }
            }

            Message::Copy => self.copy(desk),

            Message::Copied(failed) => {
                self.copies = self.copies.saturating_sub(1);

                match failed {
                    Some(error) => {
                        self.closes_once_done = false;
                        desk.say(error.to_string());
                    }

                    None => {
                        desk.say("Copied");
                        self.close_if_it_was_waiting(desk);
                    }
                }
            }

            Message::Dropped(error) => desk.say(error.to_string()),
            Message::Save => self.save(desk),

            Message::SaveAs => {
                self.settle();
                self.ask_where(desk);
            }

            Message::Chosen(chosen) => {
                self.is_asking_where = false;

                match &*chosen {
                    Ok(Some(path)) => self.keep(path.clone(), desk),
                    Ok(None) => {}
                    Err(error) => desk.say(error.to_string()),
                }
            }

            Message::Saved { number, kept } => {
                self.is_saving = false;

                match &*kept {
                    Ok(path) => {
                        self.path.clone_from(path);

                        if let Some(board) = &mut self.board {
                            board.is_saved_at(number);
                        }

                        desk.say(format!("Saved as {}", name_of(path)));
                        self.close_if_it_was_waiting(desk);
                    }

                    Err(error) => {
                        self.closes_once_done = false;
                        desk.say(error.to_string());
                    }
                }
            }

            Message::Discard => self.leave(desk),
        }
    }

    fn asked_to_close(&mut self, desk: &mut Desk<Message>) {
        match self.closing() {
            Closing::Now => self.leave(desk),

            Closing::OnceDone => {
                self.closes_once_done = true;
                desk.say("Closing in a moment");
            }

            Closing::AsksFirst => desk.ask(
                Question::new(
                    "Close without saving?".to_owned(),
                    "What you marked since it was last saved is lost.".to_owned(),
                    "Close without saving",
                    Message::Discard,
                )
                .or("Keep editing")
                .unless_sure(),
            ),
        }
    }

    fn commands(&self) -> Vec<Command<Message>> {
        let control = |key| Chord::new(Modifiers::CONTROL, key);
        let shifted = |key| Chord::new(Modifiers::CONTROL | Modifiers::SHIFT, key);

        vec![
            Command::new(Icon::Undo, "Undo", Message::Undo).on(control(Key::Letter('z'))),
            Command::new(Icon::Redo, "Redo", Message::Redo).on(shifted(Key::Letter('z'))),
            Command::new(Icon::Copy, "Copy the picture", Message::Copy)
                .on(control(Key::Letter('c'))),
            Command::new(Icon::Save, "Save", Message::Save).on(control(Key::Letter('s'))),
            Command::new(Icon::SaveAs, "Save as", Message::SaveAs).on(shifted(Key::Letter('s'))),
            Command::new(Icon::Close, "Stop what is being drawn", Message::Cancel)
                .on(Chord::new(Modifiers::NONE, Key::Escape)),
        ]
    }
}

pub fn run(path: PathBuf) -> Result<()> {
    Ok(vde_toolkit::run(Editor::of(path))?)
}

fn colours() -> [Rgb; 9] {
    let accent = |accent: Accent| accent.seen_in(Appearance::Light, None);

    [
        RED,
        accent(Accent::Orange),
        Rgb::new(0xff, 0xd6, 0x0a),
        accent(Accent::Green),
        accent(Accent::Blue),
        accent(Accent::Purple),
        accent(Accent::Pink),
        Rgb::new(0xff, 0xff, 0xff),
        Rgb::new(0, 0, 0),
    ]
}

fn opened(path: &Path) -> Result<Opened> {
    const SIDE_OF_A_DRAWING: u32 = 4096;

    let pixels = vde_picture::read(path, SIDE_OF_A_DRAWING)?;
    let mut fonts = Fonts::default();
    let brush = Brush {
        tool: Tool::Text,
        colour: RED,
        thickness: Thickness::Medium,
        unit: 1.0,
    };

    brush.written(&mut fonts, At::default(), "Aa0123456789");

    Ok(Opened {
        size: pixels.size,
        tiles: tiled(&pixels),
        fonts: Arc::new(Mutex::new(fonts)),
    })
}

fn chosen(choosing: &Choosing, asked: &Asked) -> Result<Option<PathBuf>> {
    let not_asked = |source| Error::NotAsked { source };
    let mut told = Vec::new();

    choosing.told(&mut told).map_err(not_asked)?;

    let arguments = [Choosing::ASKED_BY.to_owned()];
    let Some(answer) = answered_by("vde-files", arguments, &told, asked).map_err(not_asked)? else {
        return Ok(None);
    };
    let chosen = Chosen::heard(answer.as_slice()).map_err(not_asked)?;

    Ok(chosen.paths.into_iter().next())
}

#[cfg(test)]
mod tests {
    use std::{env, fs, path::PathBuf, process, sync::Arc};

    use parking_lot::Mutex;
    use vde_core::{Pixels, Rect, Size};
    use vde_toolkit::{App, Desk, Stroke, render::Fonts};

    use super::{Closing, Editor, Message, Opened};
    use crate::{
        board::{tests::striped, tiled},
        marks::Tool,
    };

    const SIZE: Size = Size {
        width: 400,
        height: 300,
    };

    fn editor() -> Editor {
        let mut editor = Editor::of(PathBuf::from("/nowhere/a.png"));
        let opened = Opened {
            size: SIZE,
            tiles: tiled(&striped(SIZE)),
            fonts: Arc::new(Mutex::new(Fonts::default())),
        };

        told(&mut editor, [Message::Opened(Arc::new(Ok(opened)))]);
        editor
    }

    fn told(editor: &mut Editor, messages: impl IntoIterator<Item = Message>) {
        let mut desk = Desk::default();

        for message in messages {
            editor.update(message, &mut desk);
        }
    }

    fn dragged(editor: &mut Editor, from: (f32, f32), to: (f32, f32)) {
        let shares = |(x, y): (f32, f32)| {
            let crop = editor.board.as_ref().unwrap().crop().size;

            (x / crop.width as f32, y / crop.height as f32)
        };
        let ((across, down), (to_across, to_down)) = (shares(from), shares(to));

        told(
            editor,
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

    fn shown(editor: &Editor) -> Pixels {
        editor.board.as_ref().unwrap().flat().pixels()
    }

    #[test]
    fn what_is_dragged_is_marked_and_taken_back_again() {
        let mut editor = editor();

        assert_eq!(editor.closing(), Closing::Now);
        assert_eq!(editor.title(), "a.png");

        dragged(&mut editor, (10.0, 10.0), (200.0, 150.0));

        assert_ne!(shown(&editor), striped(SIZE));
        assert_eq!(editor.closing(), Closing::AsksFirst);
        assert_eq!(editor.title(), "a.png (not saved)");

        told(&mut editor, [Message::Undo]);

        assert_eq!(shown(&editor), striped(SIZE));
        assert_eq!(editor.closing(), Closing::Now);

        told(&mut editor, [Message::Redo]);

        assert_ne!(shown(&editor), striped(SIZE));
    }

    #[test]
    fn a_drag_with_the_crop_keeps_what_was_dragged_over_and_strokes_go_by_it() {
        let mut editor = editor();

        told(&mut editor, [Message::Pick(Tool::Crop)]);
        dragged(&mut editor, (300.0, 250.0), (100.0, 50.0));

        assert_eq!(
            editor.board.as_ref().unwrap().crop(),
            Rect::new(100, 50, 200, 200)
        );

        dragged(&mut editor, (100.0, 100.0), (101.0, 101.0));

        assert_eq!(
            shown(&editor).size,
            Size {
                width: 200,
                height: 200,
            }
        );

        told(&mut editor, [Message::Pick(Tool::Pen)]);
        dragged(&mut editor, (0.0, 100.0), (200.0, 100.0));

        let pixels = shown(&editor);
        let middle = (100 * 200 + 100) * 4;

        assert_eq!(pixels.bytes[middle..middle + 3], [0x24, 0x1b, 0xe0]);
    }

    #[test]
    fn text_is_marked_as_it_is_typed_kept_by_enter_and_dropped_by_escape() {
        let mut editor = editor();
        let click = |editor: &mut Editor| {
            told(
                editor,
                [
                    Stroke::Begins {
                        across: 0.25,
                        down: 0.5,
                    },
                    Stroke::Ends,
                ]
                .map(Message::Stroke),
            );
        };

        told(&mut editor, [Message::Pick(Tool::Text)]);
        click(&mut editor);
        told(&mut editor, [Message::Typed("Hi".to_owned())]);

        let typed = shown(&editor);

        assert_ne!(typed, striped(SIZE));
        assert_eq!(editor.closing(), Closing::AsksFirst);

        told(&mut editor, [Message::Cancel]);

        assert_eq!(shown(&editor), striped(SIZE));
        assert_eq!(editor.closing(), Closing::Now);

        click(&mut editor);
        told(
            &mut editor,
            [Message::Typed("Hi".to_owned()), Message::Written],
        );

        assert_eq!(shown(&editor), typed);
        assert!(editor.writing.is_none());
        assert!(editor.board.as_ref().unwrap().can_undo());

        click(&mut editor);
        told(&mut editor, [Message::Written]);
        told(&mut editor, [Message::Undo]);

        assert_eq!(shown(&editor), striped(SIZE));
    }

    #[test]
    fn what_is_saved_is_no_longer_asked_about_and_a_window_waits_for_saving_and_copying() {
        let folder = env::temp_dir().join(format!("vde-shot-editor-{}", process::id()));
        let path = folder.join("b.png");

        fs::create_dir_all(&folder).unwrap();

        let mut editor = editor();

        editor.path.clone_from(&path);
        dragged(&mut editor, (10.0, 10.0), (200.0, 150.0));

        let number = editor.board.as_ref().unwrap().stands_at();

        editor.is_saving = true;

        assert_eq!(editor.closing(), Closing::OnceDone);

        told(
            &mut editor,
            [Message::Saved {
                number,
                kept: Arc::new(Ok(path.clone())),
            }],
        );

        assert_eq!(editor.closing(), Closing::Now);

        editor.copies = 1;

        assert_eq!(editor.closing(), Closing::OnceDone);

        told(&mut editor, [Message::Copied(None)]);

        assert_eq!(editor.closing(), Closing::Now);

        fs::remove_dir_all(folder).unwrap();
    }
}
