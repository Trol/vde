use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    mem,
    sync::Arc,
};

use vde_core::{Picture, Pixels, Rect, Size};
use vde_toolkit::Piece;

use crate::{
    marks::{Mark, Shape, blend},
    part::cut,
};

const TILE: i32 = 256;

pub type Halvings = Arc<[Picture]>;

type Cells = HashMap<(i32, i32), [u8; 4]>;

#[derive(Clone, Copy, Debug)]
struct Grid {
    size: Size,
}

#[derive(Debug)]
enum Drawn {
    Layers(Vec<(Vec<Shape>, Vec<u8>)>),
    Pixelated(Rect),
}

#[derive(Debug)]
struct Wet {
    before: Halvings,
    made: Arc<Pixels>,
    drawn: Drawn,
}

#[derive(Debug)]
struct Draft {
    mark: Mark,
    wet: BTreeMap<usize, Wet>,
    cells: Cells,
}

#[derive(Debug)]
enum Change {
    Painted {
        tiles: Vec<(usize, Arc<Pixels>)>,
        is_numbered: bool,
    },
    Cropped(Rect),
}

#[derive(Debug)]
struct Step {
    number: u64,
    change: Change,
}

#[derive(Debug)]
pub struct Board {
    grid: Grid,
    crop: Rect,
    kept: Vec<Arc<Pixels>>,
    shown: Vec<Halvings>,
    draft: Option<Draft>,
    done: Vec<Step>,
    undone: Vec<Step>,
    stepped: u64,
    saved: u64,
}

#[derive(Debug)]
pub struct Flat {
    grid: Grid,
    crop: Rect,
    tiles: Vec<Arc<Pixels>>,
}

impl Grid {
    const fn across(self) -> i32 {
        (self.size.width + TILE - 1) / TILE
    }

    const fn down(self) -> i32 {
        (self.size.height + TILE - 1) / TILE
    }

    const fn whole(self) -> Rect {
        Rect::new(0, 0, self.size.width, self.size.height)
    }

    fn area(self, tile: usize) -> Rect {
        let across = self.across().max(1) as usize;
        let left = (tile % across) as i32 * TILE;
        let top = (tile / across) as i32 * TILE;

        Rect::new(
            left,
            top,
            TILE.min(self.size.width - left),
            TILE.min(self.size.height - top),
        )
    }

    fn all(self) -> impl Iterator<Item = usize> {
        0..(self.across() * self.down()).max(0) as usize
    }

    fn meeting(self, area: Rect) -> impl Iterator<Item = usize> {
        let part = area.shared_with(&self.whole()).unwrap_or_default();
        let span = |from: i32, to: i32| from / TILE..(to + TILE - 1) / TILE;

        let across = span(part.origin.x, part.right());

        span(part.origin.y, part.bottom())
            .flat_map(move |row| across.clone().map(move |column| (row, column)))
            .filter(move |_| !part.is_empty())
            .map(move |(row, column)| (row * self.across() + column) as usize)
    }
}

impl Board {
    pub fn new(size: Size, tiles: Vec<Arc<Pixels>>) -> Self {
        let grid = Grid { size };

        Self {
            grid,
            crop: grid.whole(),
            shown: tiles
                .iter()
                .map(|tile| halvings(Pixels::clone(tile)))
                .collect(),
            kept: tiles,
            draft: None,
            done: Vec::new(),
            undone: Vec::new(),
            stepped: 0,
            saved: 0,
        }
    }

    pub const fn crop(&self) -> Rect {
        self.crop
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    pub fn stands_at(&self) -> u64 {
        self.done.last().map_or(0, |step| step.number)
    }

    pub fn is_unsaved(&self) -> bool {
        self.stands_at() != self.saved
    }

    pub const fn is_saved_at(&mut self, number: u64) {
        self.saved = number;
    }

    pub fn next_number(&self) -> usize {
        let numbered = self.done.iter().filter(|step| {
            matches!(
                step.change,
                Change::Painted {
                    is_numbered: true,
                    ..
                }
            )
        });

        numbered.count() + 1
    }

    pub fn pieces(&self) -> Vec<Piece> {
        self.grid
            .meeting(self.crop)
            .map(|tile| {
                let area = self.grid.area(tile);

                Piece {
                    at: Rect {
                        origin: vde_core::Point {
                            x: area.origin.x - self.crop.origin.x,
                            y: area.origin.y - self.crop.origin.y,
                        },
                        ..area
                    },
                    halvings: Arc::clone(&self.shown[tile]),
                }
            })
            .collect()
    }

    pub fn look_at(&mut self, area: Rect) {
        self.crop = area.shared_with(&self.grid.whole()).unwrap_or_default();
    }

    pub fn marked(&self) -> Vec<(Rect, Picture)> {
        let painted = self.done.iter().flat_map(|step| match &step.change {
            Change::Painted { tiles, .. } => tiles.as_slice(),
            Change::Cropped(_) => &[],
        });
        let wet = self.draft.iter().flat_map(|draft| draft.wet.keys());
        let tiles: BTreeSet<usize> = painted.map(|(tile, _)| tile).chain(wet).copied().collect();

        tiles
            .into_iter()
            .filter_map(|tile| Some((self.grid.area(tile), self.shown[tile].first()?.clone())))
            .collect()
    }

    pub fn flat(&self) -> Flat {
        let mut tiles = self.kept.clone();

        for (tile, wet) in self.draft.iter().flat_map(|draft| &draft.wet) {
            tiles[*tile] = Arc::clone(&wet.made);
        }

        Flat {
            grid: self.grid,
            crop: self.crop,
            tiles,
        }
    }

    pub fn draw(&mut self, mark: Mark) {
        if self
            .draft
            .as_ref()
            .is_some_and(|draft| !draft.mark.looks_like(&mark))
        {
            self.drop_the_draft();
        }

        let mut draft = self.draft.take().unwrap_or_else(|| Draft {
            mark: mark.clone(),
            wet: BTreeMap::new(),
            cells: Cells::new(),
        });

        draft.mark = mark;

        match &draft.mark {
            Mark::Pixelated { area, cell } => {
                let (area, cell) = (*area, *cell);

                self.pixelate(&mut draft, area, cell);
            }

            Mark::Painted(_) | Mark::Numbered(_) => self.paint(&mut draft),
        }

        self.draft = Some(draft);
    }

    pub fn commit(&mut self) {
        let Some(draft) = self.draft.take().filter(|draft| !draft.wet.is_empty()) else {
            return;
        };
        let change = Change::Painted {
            tiles: draft
                .wet
                .into_iter()
                .map(|(tile, wet)| (tile, mem::replace(&mut self.kept[tile], wet.made)))
                .collect(),
            is_numbered: matches!(draft.mark, Mark::Numbered(_)),
        };

        self.step(change);
    }

    pub fn drop_the_draft(&mut self) {
        for (tile, wet) in self.draft.take().into_iter().flat_map(|draft| draft.wet) {
            self.shown[tile] = wet.before;
        }
    }

    pub fn crop_to(&mut self, area: Rect) {
        self.drop_the_draft();

        let Some(area) = area.shared_with(&self.crop) else {
            return;
        };

        if area != self.crop {
            let before = mem::replace(&mut self.crop, area);

            self.step(Change::Cropped(before));
        }
    }

    pub fn undo(&mut self) {
        self.drop_the_draft();

        if let Some(mut step) = self.done.pop() {
            self.turn(&mut step.change);
            self.undone.push(step);
        }
    }

    pub fn redo(&mut self) {
        self.drop_the_draft();

        if let Some(mut step) = self.undone.pop() {
            self.turn(&mut step.change);
            self.done.push(step);
        }
    }

    fn step(&mut self, change: Change) {
        self.stepped += 1;
        self.undone.clear();
        self.done.push(Step {
            number: self.stepped,
            change,
        });
    }

    fn turn(&mut self, change: &mut Change) {
        match change {
            Change::Painted { tiles, .. } => {
                for (tile, other) in tiles {
                    mem::swap(&mut self.kept[*tile], other);
                    self.shown[*tile] = halvings(Pixels::clone(&self.kept[*tile]));
                }
            }

            Change::Cropped(other) => mem::swap(&mut self.crop, other),
        }
    }

    fn paint(&mut self, draft: &mut Draft) {
        let layers = draft.mark.layers();
        let mut wanted: BTreeMap<usize, Vec<Vec<Shape>>> = BTreeMap::new();

        for (place, layer) in layers.iter().enumerate() {
            for shape in &layer.shapes {
                for tile in self.grid.meeting(shape.bounds()) {
                    wanted
                        .entry(tile)
                        .or_insert_with(|| vec![Vec::new(); layers.len()])[place]
                        .push(shape.clone());
                }
            }
        }

        draft.wet.retain(|tile, wet| {
            let is_still_wet = wanted.contains_key(tile);

            if !is_still_wet {
                self.shown[*tile] = Arc::clone(&wet.before);
            }

            is_still_wet
        });

        for (tile, shapes) in wanted {
            let area = self.grid.area(tile);
            let room = (area.size.width * area.size.height) as usize;
            let wet = draft.wet.entry(tile).or_insert_with(|| Wet {
                before: Arc::clone(&self.shown[tile]),
                made: Arc::clone(&self.kept[tile]),
                drawn: Drawn::Layers(Vec::new()),
            });
            let Drawn::Layers(drawn) = &mut wet.drawn else {
                continue;
            };

            let is_as_it_was = drawn.len() == shapes.len()
                && drawn
                    .iter()
                    .zip(&shapes)
                    .all(|((known, _), now)| known == now);

            if is_as_it_was {
                continue;
            }

            drawn.resize_with(shapes.len(), || (Vec::new(), vec![0; room]));

            for ((known, mask), now) in drawn.iter_mut().zip(shapes) {
                let is_longer = now.starts_with(known);

                if !is_longer {
                    mask.fill(0);
                }

                let new = if is_longer { &now[known.len()..] } else { &now };

                for shape in new {
                    shape.cover(area, mask);
                }

                *known = now;
            }

            let mut pixels = Pixels::clone(&self.kept[tile]);

            for (layer, (_, mask)) in layers.iter().zip(drawn.iter()) {
                blend(&mut pixels, mask, layer.colour, layer.opacity);
            }

            wet.made = Arc::new(pixels.clone());
            self.shown[tile] = halvings(pixels);
        }
    }

    fn pixelate(&mut self, draft: &mut Draft, area: Rect, cell: i32) {
        let area = area.shared_with(&self.grid.whole()).unwrap_or_default();
        let wanted: BTreeMap<usize, Rect> = self
            .grid
            .meeting(area)
            .filter_map(|tile| Some((tile, self.grid.area(tile).shared_with(&area)?)))
            .collect();

        draft.wet.retain(|tile, wet| {
            let is_still_wet = wanted.contains_key(tile);

            if !is_still_wet {
                self.shown[*tile] = Arc::clone(&wet.before);
            }

            is_still_wet
        });

        for (tile, covered) in wanted {
            let is_as_it_was = draft.wet.get(&tile).is_some_and(
                |wet| matches!(wet.drawn, Drawn::Pixelated(known) if known == covered),
            );

            if is_as_it_was {
                continue;
            }

            let within = self.grid.area(tile);
            let mut pixels = Pixels::clone(&self.kept[tile]);

            for (column, row) in cells_of(covered, cell, self.grid.size) {
                let whole = cell_area((column, row), cell, self.grid.size);
                let colour = match draft.cells.get(&(column, row)) {
                    Some(colour) => *colour,

                    None => {
                        let colour = self.average(whole);

                        draft.cells.insert((column, row), colour);
                        colour
                    }
                };

                if let Some(part) = whole.shared_with(&covered) {
                    fill(&mut pixels, within, part, colour);
                }
            }

            let before = draft
                .wet
                .remove(&tile)
                .map_or_else(|| Arc::clone(&self.shown[tile]), |wet| wet.before);

            draft.wet.insert(
                tile,
                Wet {
                    before,
                    made: Arc::new(pixels.clone()),
                    drawn: Drawn::Pixelated(covered),
                },
            );
            self.shown[tile] = halvings(pixels);
        }
    }

    fn average(&self, area: Rect) -> [u8; 4] {
        let mut sums = [0_u64; 4];

        for tile in self.grid.meeting(area) {
            let within = self.grid.area(tile);
            let Some(part) = within.shared_with(&area) else {
                continue;
            };
            let below = &self.kept[tile];

            for y in part.origin.y..part.bottom() {
                for pixel in &below.bytes.as_chunks::<4>().0[row_of(within, part, y)] {
                    for (sum, held) in sums.iter_mut().zip(pixel) {
                        *sum += u64::from(*held);
                    }
                }
            }
        }

        let count = (area.size.width as u64 * area.size.height as u64).max(1);

        sums.map(|sum| ((sum + count / 2) / count) as u8)
    }
}

impl Flat {
    pub fn pixels(&self) -> Pixels {
        let mut pixels = Pixels::clear(self.crop.size);

        for tile in self.grid.meeting(self.crop) {
            let within = self.grid.area(tile);
            let Some(part) = within.shared_with(&self.crop) else {
                continue;
            };

            for y in part.origin.y..part.bottom() {
                let from = row_of(within, part, y);
                let to = row_of(self.crop, part, y);

                pixels.bytes.as_chunks_mut::<4>().0[to]
                    .copy_from_slice(&self.tiles[tile].bytes.as_chunks::<4>().0[from]);
            }
        }

        pixels
    }
}

pub fn tiled(pixels: &Pixels) -> Vec<Arc<Pixels>> {
    let grid = Grid { size: pixels.size };

    grid.all()
        .map(|tile| Arc::new(cut(pixels, grid.area(tile))))
        .collect()
}

fn row_of(within: Rect, part: Rect, y: i32) -> std::ops::Range<usize> {
    let start =
        ((y - within.origin.y) * within.size.width + part.origin.x - within.origin.x) as usize;

    start..start + part.size.width as usize
}

fn fill(pixels: &mut Pixels, within: Rect, part: Rect, colour: [u8; 4]) {
    for y in part.origin.y..part.bottom() {
        pixels.bytes.as_chunks_mut::<4>().0[row_of(within, part, y)].fill(colour);
    }
}

fn cells_in(length: i32, cell: i32) -> i32 {
    (length / cell.max(1)).max(1)
}

fn cells_of(area: Rect, cell: i32, size: Size) -> impl Iterator<Item = (i32, i32)> {
    let span = move |from: i32, to: i32, length: i32| {
        let last = cells_in(length, cell) - 1;

        (from / cell.max(1)).min(last)..=((to - 1) / cell.max(1)).min(last)
    };
    let across = span(area.origin.x, area.right(), size.width);

    span(area.origin.y, area.bottom(), size.height)
        .flat_map(move |row| across.clone().map(move |column| (column, row)))
}

fn cell_area((column, row): (i32, i32), cell: i32, size: Size) -> Rect {
    let span = |place: i32, length: i32| {
        let from = place * cell;
        let to = if place + 1 < cells_in(length, cell) {
            from + cell
        } else {
            length
        };

        (from, to - from)
    };
    let (left, width) = span(column, size.width);
    let (top, height) = span(row, size.height);

    Rect::new(left, top, width, height)
}

fn halvings(pixels: Pixels) -> Halvings {
    let half = halved(&pixels);
    let quarter = halved(&half);

    Arc::from([pixels, half, quarter].map(Picture::from))
}

fn halved(pixels: &Pixels) -> Pixels {
    let Size { width, height } = pixels.size;

    let mut half = Pixels::clear(Size {
        width: (width + 1) / 2,
        height: (height + 1) / 2,
    });
    let all = pixels.bytes.as_chunks::<4>().0;
    let across = half.size.width.max(1) as usize;

    for (place, pixel) in half.bytes.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((place % across) as i32 * 2, (place / across) as i32 * 2);
        let at = |x: i32, y: i32| all[(y.min(height - 1) * width + x.min(width - 1)) as usize];

        let four = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];

        *pixel = std::array::from_fn(|part| {
            let sum: u16 = four.iter().map(|pixel| u16::from(pixel[part])).sum();

            ((sum + 2) / 4) as u8
        });
    }

    half
}

#[cfg(test)]
pub mod tests {
    use vde_core::{Pixels, Rect, Rgb, Size};
    use vde_toolkit::config::Stroked;

    use super::{Board, tiled};
    use crate::marks::{At, Brush, Mark, Tool};

    const SIZE: Size = Size {
        width: 600,
        height: 300,
    };

    pub fn striped(size: Size) -> Pixels {
        Pixels {
            size,
            bytes: (0..size.height)
                .flat_map(|y| (0..size.width).map(move |x| (x, y)))
                .flat_map(|(x, y)| {
                    let part = if (x / 3 + y / 5) % 2 == 0 { 250 } else { 20 };

                    [part, (x % 251) as u8, (y % 241) as u8, 255]
                })
                .collect(),
        }
    }

    fn board() -> Board {
        Board::new(SIZE, tiled(&striped(SIZE)))
    }

    fn brush(tool: Tool) -> Brush {
        Brush {
            tool,
            colour: Rgb::new(255, 0, 0),
            thickness: Stroked::Medium,
            unit: 1.0,
        }
    }

    fn mark(tool: Tool, points: &[(f32, f32)]) -> Mark {
        let points: Vec<At> = points.iter().map(|&(x, y)| At::new(x, y)).collect();

        brush(tool).along(&points).unwrap()
    }

    fn at(pixels: &Pixels, x: i32, y: i32) -> [u8; 4] {
        pixels.bytes.as_chunks::<4>().0[(y * pixels.size.width + x) as usize]
    }

    #[test]
    fn what_is_not_marked_is_saved_as_it_was() {
        let board = board();

        assert_eq!(board.flat().pixels(), striped(SIZE));
        assert_eq!(board.pieces().len(), 6);
        assert!(!board.is_unsaved());
    }

    #[test]
    fn a_stroke_drawn_step_by_step_is_the_stroke_drawn_at_once() {
        let points = [
            (10.0, 10.0),
            (300.5, 200.0),
            (290.0, 205.0),
            (520.0, 270.0),
            (240.0, 260.0),
            (260.0, 20.0),
        ];
        let mut once = board();
        let mut stepped = board();

        once.draw(mark(Tool::Highlighter, &points));

        for end in 1..=points.len() {
            stepped.draw(mark(Tool::Highlighter, &points[..end]));
        }

        assert_eq!(stepped.flat().pixels(), once.flat().pixels());
        assert_ne!(once.flat().pixels(), striped(SIZE));
    }

    #[test]
    fn a_shape_that_changes_under_the_hand_leaves_no_trace_of_how_it_was() {
        let mut once = board();
        let mut dragged = board();

        once.draw(mark(Tool::Line, &[(10.0, 10.0), (100.0, 40.0)]));
        dragged.draw(mark(Tool::Line, &[(10.0, 10.0), (590.0, 290.0)]));
        dragged.draw(mark(Tool::Line, &[(10.0, 10.0), (100.0, 40.0)]));

        assert_eq!(dragged.flat().pixels(), once.flat().pixels());

        dragged.drop_the_draft();

        assert_eq!(dragged.flat().pixels(), striped(SIZE));
    }

    #[test]
    fn only_what_was_marked_is_told_and_what_is_looked_at_is_no_step() {
        let mut board = board();

        assert!(board.marked().is_empty());

        board.draw(mark(Tool::Line, &[(10.0, 10.0), (50.0, 10.0)]));

        assert_eq!(board.marked().len(), 1);

        board.commit();
        board.look_at(Rect::new(5, 5, 20, 20));

        assert_eq!(board.marked().len(), 1);
        assert_eq!(
            board.flat().pixels().size,
            Size {
                width: 20,
                height: 20
            }
        );

        board.undo();

        assert!(board.marked().is_empty());
        assert!(!board.can_undo());
        assert_eq!(board.crop(), Rect::new(5, 5, 20, 20));
    }

    #[test]
    fn every_step_is_undone_and_done_again() {
        let mut board = board();

        let mut seen = vec![board.flat().pixels()];

        for mark in [
            mark(Tool::Arrow, &[(20.0, 20.0), (400.0, 200.0)]),
            mark(Tool::Pixelate, &[(200.0, 100.0), (350.0, 220.0)]),
            mark(Tool::Box, &[(250.0, 30.0), (550.0, 280.0)]),
        ] {
            board.draw(mark);
            board.commit();
            seen.push(board.flat().pixels());
        }

        board.crop_to(Rect::new(100, 50, 300, 200));
        seen.push(board.flat().pixels());

        assert_eq!(
            seen[4].size,
            Size {
                width: 300,
                height: 200,
            }
        );
        assert_eq!(at(&seen[4], 0, 0), at(&seen[3], 100, 50));

        for before in seen.iter().rev().skip(1) {
            board.undo();

            assert_eq!(&board.flat().pixels(), before);
        }

        assert!(!board.can_undo() && !board.is_unsaved());

        for after in &seen[1..] {
            board.redo();

            assert_eq!(&board.flat().pixels(), after);
        }

        assert!(!board.can_redo() && board.is_unsaved());
    }

    #[test]
    fn what_a_step_keeps_is_never_a_picture_that_is_shown() {
        let mut board = board();

        let shown_at_first = board.pieces();

        board.draw(mark(Tool::Line, &[(10.0, 10.0), (50.0, 10.0)]));
        board.commit();

        assert!(
            !shown_at_first[0].halvings[0].is_used_elsewhere(),
            "a picture of before is held, and with it what the screen keeps of it"
        );
        assert_eq!(board.pieces()[1], shown_at_first[1]);
    }

    #[test]
    fn a_new_step_forgets_what_was_undone_and_saving_is_known_of() {
        let mut board = board();
        let line = |from| mark(Tool::Line, &[(from, 10.0), (from + 50.0, 10.0)]);

        board.draw(line(10.0));
        board.commit();
        board.is_saved_at(board.stands_at());

        assert!(!board.is_unsaved());

        board.undo();

        assert!(board.is_unsaved());

        board.draw(line(100.0));
        board.commit();

        assert!(board.is_unsaved() && !board.can_redo());
    }

    #[test]
    fn what_was_pixelated_is_gone_from_the_saved_picture() {
        let area = Rect::new(100, 60, 300, 200);
        let marked = |fill: u8| {
            let mut pixels = striped(SIZE);
            let secret = |x: i32, y: i32| (120..360).contains(&x) && (80..240).contains(&y);

            for (place, pixel) in pixels.bytes.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (x, y) = (place as i32 % SIZE.width, place as i32 / SIZE.width);

                if secret(x, y) && (x + y) % 2 == 0 {
                    *pixel = [fill, fill, fill, 255];
                }

                if secret(x, y) && (x + y) % 2 == 1 {
                    *pixel = [255 - fill, 255 - fill, 255 - fill, 255];
                }
            }

            let mut board = Board::new(SIZE, tiled(&pixels));

            board.draw(mark(Tool::Pixelate, &[(100.0, 60.0), (400.0, 260.0)]));
            board.commit();
            board.flat().pixels()
        };
        let (one, other) = (marked(0), marked(255));

        assert_eq!(one, other);

        for y in area.origin.y..area.bottom() {
            for x in area.origin.x..area.right() {
                let (left, top) = (x / 36 * 36, y / 36 * 36);

                assert_eq!(
                    at(&one, x, y),
                    at(&one, left.max(area.origin.x), top.max(area.origin.y)),
                    "{x} {y}"
                );
            }
        }

        assert_eq!(at(&one, 99, 60), at(&striped(SIZE), 99, 60));
        assert_eq!(at(&one, 100, 59), at(&striped(SIZE), 100, 59));
    }

    #[test]
    fn pixelating_hides_the_marks_below_and_not_those_above() {
        let across = [(120.0, 150.0), (380.0, 150.0)];
        let region = [(100.0, 60.0), (400.0, 260.0)];
        let mut board = board();

        board.draw(mark(Tool::Line, &across));
        board.commit();
        board.draw(mark(Tool::Pixelate, &region));
        board.commit();

        let pixels = board.flat().pixels();

        assert_ne!(at(&pixels, 250, 150), [0, 0, 255, 255]);

        board.draw(mark(Tool::Line, &across));
        board.commit();

        assert_eq!(at(&board.flat().pixels(), 250, 150), [0, 0, 255, 255]);
    }

    #[test]
    fn a_region_dragged_about_is_the_region_it_ends_as() {
        let mut once = board();
        let mut dragged = board();
        let region = |to| mark(Tool::Pixelate, &[(100.0, 60.0), to]);

        once.draw(region((300.0, 200.0)));
        dragged.draw(region((590.0, 299.0)));
        dragged.draw(region((110.0, 70.0)));
        dragged.draw(region((300.0, 200.0)));

        assert_eq!(dragged.flat().pixels(), once.flat().pixels());
    }

    #[test]
    fn every_dot_has_the_next_number_and_an_undone_one_gives_it_back() {
        let mut board = board();
        let mut fonts = vde_toolkit::render::Fonts::default();

        for _ in 0..2 {
            let number = board.next_number();
            let dot = brush(Tool::Number).numbered(&mut fonts, At::new(50.0, 50.0), number);

            board.draw(dot);
            board.commit();
        }

        assert_eq!(board.next_number(), 3);

        board.undo();

        assert_eq!(board.next_number(), 2);
    }

    #[test]
    fn a_tile_is_kept_halved_and_quartered_for_when_it_is_shown_small() {
        let size = Size {
            width: 259,
            height: 5,
        };
        let board = Board::new(size, tiled(&striped(size)));
        let sizes: Vec<(i32, i32)> = board
            .pieces()
            .iter()
            .flat_map(|piece| piece.halvings.iter().map(|p| (p.size.width, p.size.height)))
            .collect();

        assert_eq!(sizes, [(256, 5), (128, 3), (64, 2), (3, 5), (2, 3), (1, 2)]);
    }
}
