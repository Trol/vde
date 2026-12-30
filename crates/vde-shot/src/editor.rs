use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    thread,
};

use vde_core::{Chord, Key, Modifiers, Rect, Rgb, Size};
use vde_toolkit::{
    App, Canvas, Command, Desk, Element, Frame, Pen, Stroke, Tone, Written,
    config::{Pictures, Settings},
    widgets::{Icon, Question},
};
use vde_work::{Asked, name_of};

use crate::{
    asking,
    board::Board,
    drawing::{Drawing, Opened},
    error::{Error, Result},
    kept,
    marks::{At, Tool},
    outline::{self, Scene},
    tools::{self, Turn},
};

#[derive(Clone)]
pub enum Message {
    Opened(Arc<Result<Opened>>),
    Pick(Tool),
    Turn(Turn),
    Erase,
    Stroke(Stroke),
    Paint,
    Typed(Written),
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

pub struct Editor {
    path: PathBuf,
    drawing: Drawing,
    tools: Vec<Tool>,
    over: Option<At>,
    failed: Option<String>,
    is_saving: bool,
    copies: u32,
    is_asking_where: bool,
    closes_once_done: bool,
    asked: Asked,
}

impl Editor {
    pub fn of(path: PathBuf, pictures: &Pictures) -> Self {
        Self {
            path,
            drawing: Drawing::by(pictures, Tool::Arrow),
            tools: {
                let mut tools = tools::all_of(pictures);

                tools.insert(1, Tool::Crop);
                tools
            },
            over: None,
            failed: None,
            is_saving: false,
            copies: 0,
            is_asking_where: false,
            closes_once_done: false,
            asked: Asked::default(),
        }
    }

    fn take(&mut self, opened: &Result<Opened>) {
        match opened {
            Ok(opened) => self.drawing.take(opened),
            Err(error) => self.failed = Some(error.to_string()),
        }
    }

    fn at(&self, across: f32, down: f32) -> Option<At> {
        let Rect { origin, size } = self.drawing.board.as_ref()?.crop();

        Some(At::new(
            origin.x as f32 + across * size.width as f32,
            origin.y as f32 + down * size.height as f32,
        ))
    }

    fn stroke(&mut self, stroke: Stroke, desk: &mut Desk<Message>) {
        match stroke {
            Stroke::Over { across, down } => self.over = self.at(across, down),

            Stroke::Begins { across, down } => {
                if let Some(at) = self.at(across, down) {
                    self.drawing.begin(at);
                }
            }

            Stroke::Goes { across, down } => {
                if let Some(at) = self.at(across, down) {
                    self.drawing.go(at, || desk.post().send(Message::Paint));
                }
            }

            Stroke::Ends => self.drawing.end(),
        }
    }

    fn save(&mut self, desk: &mut Desk<Message>) {
        self.drawing.settle();

        let Some(board) = &self.drawing.board else {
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

        let Some(board) = &self.drawing.board else {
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
        if self.drawing.board.is_none() || self.is_asking_where {
            return;
        }

        let choosing = asking::beside(&self.path);
        let asked = self.asked.clone();
        let post = desk.post();

        self.is_asking_where = true;

        thread::spawn(move || {
            post.send(Message::Chosen(Arc::new(asking::chosen(&choosing, &asked))));
        });
    }

    fn copy(&mut self, desk: &mut Desk<Message>) {
        self.drawing.settle();

        let Some(board) = &self.drawing.board else {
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
        if self.is_saving || self.copies > 0 {
            Closing::OnceDone
        } else if self.drawing.has_text()
            || self.drawing.board.as_ref().is_some_and(Board::is_unsaved)
        {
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
        let can = |means: Message| self.drawing.board.is_some().then_some(means);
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

        all.push(Element::Spread);
        all.extend(tools::undo_and_redo(
            &self.drawing,
            Message::Undo,
            Message::Redo,
        ));
        all.extend([
            Element::Fence(0.5),
            Element::icon(Icon::Copy, can(Message::Copy)).told("Copy (Ctrl+C)"),
            Element::icon(Icon::Save, can(Message::Save)).told("Save (Ctrl+S)"),
            Element::icon(Icon::SaveAs, can(Message::SaveAs)).told("Save as (Ctrl+Shift+S)"),
        ]);

        Element::row(all)
    }

    fn footer(&self) -> Element<Message> {
        let mut all = tools::options(&self.drawing.brush_for_options(), Message::Turn);

        if self.drawing.has_chosen() {
            all.push(Element::icon(Icon::Trash, Some(Message::Erase)).told("Remove (Delete)"));
        }

        all.push(Element::Spread);

        if let Some(board) = &self.drawing.board {
            let Size { width, height } = board.crop().size;

            all.push(Element::toned(format!("{width} × {height}"), Tone::Faint));
        }

        Element::row(all)
    }

    fn over(&self) -> Option<Pen> {
        let crop = self.drawing.board.as_ref()?.crop();
        let cut = (self.drawing.brush.tool == Tool::Crop)
            .then(|| self.drawing.cut_out())
            .flatten();
        let shown = self.drawing.shown();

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

            let scene = Scene {
                picture: crop,
                on_the_screen: picture,
            };

            outline::draw(&shown, scene, on);
        }))
    }

    fn typed_on(&self, canvas: Canvas<Message>, crop: Rect) -> Element<Message> {
        let scene = move |on_the_screen| Scene {
            picture: crop,
            on_the_screen,
        };

        outline::typed_on(
            &self.drawing,
            Element::Canvas(canvas),
            scene,
            Message::Typed,
            Message::Written,
        )
    }

    fn body(&self) -> Element<Message> {
        const AROUND: f32 = 14.0;

        if let Some(board) = &self.drawing.board {
            let canvas = Canvas {
                key: "picture".to_owned(),
                size: board.crop().size,
                tall: 0.0,
                pieces: board.pieces().into(),
                over: self.over(),
                stroked: Rc::new(Message::Stroke),
            };

            return Element::around(AROUND, AROUND, self.typed_on(canvas, board.crop()));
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

    fn pointer(&self) -> &'static str {
        self.over.and_then(|at| self.drawing.pointer(at)).unwrap_or(
            if self.drawing.brush.tool == Tool::Select {
                "default"
            } else {
                "crosshair"
            },
        )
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

            Message::Pick(tool) => self.drawing.pick(tool),

            Message::Turn(turn) => {
                self.drawing.change_the_brush(|brush| turn.make(brush));
                tools::remember(self.drawing.brush);
            }

            Message::Erase => self.drawing.erase(),
            Message::Stroke(stroke) => self.stroke(stroke, desk),
            Message::Paint => self.drawing.paint(),
            Message::Typed(Written { field, composing }) => self.drawing.write(field, composing),
            Message::Written => self.drawing.settle(),
            Message::Cancel => self.drawing.cancel(),
            Message::Undo => self.drawing.undo(),
            Message::Redo => self.drawing.redo(),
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
                self.drawing.settle();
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

                        if let Some(board) = &mut self.drawing.board {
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

        let mut commands = vec![
            Command::new(Icon::Undo, "Undo", Message::Undo).on(control(Key::Letter('z'))),
            Command::new(Icon::Redo, "Redo", Message::Redo).on(shifted(Key::Letter('z'))),
            Command::new(Icon::Copy, "Copy the picture", Message::Copy)
                .on(control(Key::Letter('c'))),
            Command::new(Icon::Save, "Save", Message::Save).on(control(Key::Letter('s'))),
            Command::new(Icon::SaveAs, "Save as", Message::SaveAs).on(shifted(Key::Letter('s'))),
            Command::new(Icon::Close, "Stop what is being drawn", Message::Cancel)
                .on(Chord::new(Modifiers::NONE, Key::Escape)),
        ];

        if self.drawing.has_chosen() {
            for key in [Key::Delete, Key::Backspace] {
                commands.push(
                    Command::new(Icon::Trash, "Remove what is chosen", Message::Erase)
                        .on(Chord::new(Modifiers::NONE, key)),
                );
            }
        }

        commands
    }
}

pub fn run(path: PathBuf) -> Result<()> {
    let pictures = Settings::load().unwrap_or_default().pictures;

    Ok(vde_toolkit::run(Editor::of(path, &pictures))?)
}

fn opened(path: &Path) -> Result<Opened> {
    const SIDE_OF_A_DRAWING: u32 = 4096;

    Ok(Opened::of(&vde_picture::read(path, SIDE_OF_A_DRAWING)?))
}

#[cfg(test)]
mod tests {
    use std::{env, fs, path::PathBuf, process, sync::Arc};

    use parking_lot::Mutex;
    use vde_core::{Pixels, Rect, Size};
    use vde_toolkit::{
        App, Desk, Stroke, Written, config::Pictures, render::Fonts, widgets::TextField,
    };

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
        let mut editor = Editor::of(PathBuf::from("/nowhere/a.png"), &Pictures::default());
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

    fn typed_in(text: &str) -> Message {
        Message::Typed(Written {
            field: TextField::with(text),
            composing: String::new(),
        })
    }

    fn dragged(editor: &mut Editor, from: (f32, f32), to: (f32, f32)) {
        let shares = |(x, y): (f32, f32)| {
            let crop = editor.drawing.board.as_ref().unwrap().crop().size;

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
        editor.drawing.board.as_ref().unwrap().flat().pixels()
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
            editor.drawing.board.as_ref().unwrap().crop(),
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
        told(&mut editor, [typed_in("Hi")]);

        let typed = shown(&editor);

        assert_ne!(typed, striped(SIZE));
        assert_eq!(editor.closing(), Closing::AsksFirst);

        told(&mut editor, [Message::Cancel]);

        assert_eq!(shown(&editor), striped(SIZE));
        assert_eq!(editor.closing(), Closing::Now);

        click(&mut editor);
        told(&mut editor, [typed_in("Hi"), Message::Written]);

        assert_eq!(shown(&editor), typed);
        assert!(editor.drawing.writing.is_none());
        assert!(editor.drawing.board.as_ref().unwrap().can_undo());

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

        let number = editor.drawing.board.as_ref().unwrap().stands_at();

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
