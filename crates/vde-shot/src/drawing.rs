use std::sync::Arc;

use parking_lot::Mutex;
use vde_core::{Pixels, Rect, Size};
use vde_toolkit::{
    config::{Pictures, Stroked},
    render::Fonts,
};

use crate::{
    board::{Board, tiled},
    marks::{At, Brush, Tool, between},
};

#[derive(Clone)]
pub struct Opened {
    pub size: Size,
    pub tiles: Vec<Arc<Pixels>>,
    pub fonts: Arc<Mutex<Fonts>>,
}

pub struct Writing {
    pub at: At,
    pub text: String,
    pub turn: u32,
    pub width: f32,
    pub height: f32,
}

pub struct Drawing {
    pub board: Option<Board>,
    pub brush: Brush,
    pub writing: Option<Writing>,
    fonts: Option<Arc<Mutex<Fonts>>>,
    points: Vec<At>,
    awaits_paint: bool,
    turns: u32,
}

impl Opened {
    pub fn of(pixels: &Pixels) -> Self {
        let mut fonts = Fonts::default();
        let brush = Brush {
            tool: Tool::Text,
            colour: Pictures::RED,
            thickness: Stroked::Medium,
            unit: 1.0,
        };

        brush.written(&mut fonts, At::default(), "Aa0123456789");

        Self {
            size: pixels.size,
            tiles: tiled(pixels),
            fonts: Arc::new(Mutex::new(fonts)),
        }
    }
}

impl Drawing {
    pub fn by(pictures: &Pictures) -> Self {
        Self {
            board: None,
            brush: Brush {
                tool: Tool::default(),
                colour: pictures.colour,
                thickness: pictures.stroke,
                unit: 1.0,
            },
            writing: None,
            fonts: None,
            points: Vec::new(),
            awaits_paint: false,
            turns: 0,
        }
    }

    pub fn take(&mut self, opened: &Opened) {
        const LONG: f32 = 1920.0;
        const SHORT: f32 = 1080.0;

        let Size { width, height } = opened.size;
        let by_length = width.max(height) as f32 / LONG;
        let by_breadth = width.min(height) as f32 / SHORT;

        self.brush.unit = by_length.min(by_breadth).clamp(1.0, 4.0);
        self.board = Some(Board::new(opened.size, opened.tiles.clone()));
        self.fonts = Some(Arc::clone(&opened.fonts));
    }

    pub fn has_text(&self) -> bool {
        self.writing
            .as_ref()
            .is_some_and(|writing| !writing.text.is_empty())
    }

    pub fn is_under_way(&self) -> bool {
        self.writing.is_some() || !self.points.is_empty()
    }

    pub fn begin(&mut self, at: At) {
        self.settle();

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

    pub fn go(&mut self, at: At, asks_to_be_painted: impl FnOnce() -> bool) {
        let Some(&last) = self.points.last() else {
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
            self.awaits_paint = asks_to_be_painted();
        }
    }

    pub fn paint(&mut self) {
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

    pub fn settle_the_drag(&mut self) {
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

    pub fn settle(&mut self) {
        self.settle_the_drag();

        if self.writing.take().is_some()
            && let Some(board) = &mut self.board
        {
            board.commit();
        }
    }

    pub fn cut_out(&self) -> Option<Rect> {
        Some(between(
            self.points.first()?.rounded(),
            self.points.last()?.rounded(),
        ))
    }

    pub fn write(&mut self, text: String) {
        if let Some(writing) = &mut self.writing {
            writing.text = text;
            self.write_anew();
        }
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

    pub fn change_the_brush(&mut self, change: impl FnOnce(&mut Brush)) {
        change(&mut self.brush);

        if let Some(writing) = &mut self.writing {
            self.turns += 1;
            writing.turn = self.turns;
            self.write_anew();
        }
    }

    pub fn pick(&mut self, tool: Tool) {
        self.settle();
        self.brush.tool = tool;
    }

    pub fn cancel(&mut self) {
        self.writing = None;
        self.points.clear();

        if let Some(board) = &mut self.board {
            board.drop_the_draft();
        }
    }

    pub fn undo(&mut self) {
        self.settle();

        if let Some(board) = &mut self.board {
            board.undo();
        }
    }

    pub fn redo(&mut self) {
        self.settle();

        if let Some(board) = &mut self.board {
            board.redo();
        }
    }
}
