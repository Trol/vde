use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    mem,
    sync::Arc,
};

use vde_core::{Picture, Pixels, Rect, Size};
use vde_toolkit::Piece;

use crate::{
    marks::{At, Mark, Shape, blend},
    part::cut,
    things::{Thing, What},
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
    Coarse(Rect),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Coarse {
    InSquares,
    Smoothly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Between {
    lower: i32,
    upper: i32,
    share: u32,
}

#[derive(Debug)]
struct Wet {
    before: Halvings,
    made: Arc<Pixels>,
    drawn: Drawn,
}

#[derive(Debug)]
struct Draft {
    thing: Arc<Thing>,
    wet: BTreeMap<usize, Wet>,
    cells: Cells,
}

#[derive(Debug)]
struct Lifted {
    place: usize,
    thing: Arc<Thing>,
}

#[derive(Clone, Debug)]
struct State {
    things: Vec<Arc<Thing>>,
    crop: Rect,
}

#[derive(Debug)]
struct Step {
    number: u64,
    other: State,
}

#[derive(Debug)]
pub struct Board {
    grid: Grid,
    state: State,
    bare: Vec<Arc<Pixels>>,
    kept: Vec<Arc<Pixels>>,
    shown: Vec<Halvings>,
    draft: Option<Draft>,
    lifted: Option<Lifted>,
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
            state: State {
                things: Vec::new(),
                crop: grid.whole(),
            },
            shown: tiles
                .iter()
                .map(|tile| halvings(Pixels::clone(tile)))
                .collect(),
            bare: tiles.clone(),
            kept: tiles,
            draft: None,
            lifted: None,
            done: Vec::new(),
            undone: Vec::new(),
            stepped: 0,
            saved: 0,
        }
    }

    pub const fn crop(&self) -> Rect {
        self.state.crop
    }

    pub fn thing(&self, place: usize) -> Option<&Arc<Thing>> {
        self.state.things.get(place)
    }

    pub fn thing_at(&self, at: At, reach: f32) -> Option<usize> {
        self.state
            .things
            .iter()
            .rposition(|thing| thing.is_at(at, reach))
    }

    pub fn topmost_like(&self, thing: Option<&Arc<Thing>>) -> Option<usize> {
        let thing = thing?;

        self.state
            .things
            .iter()
            .rposition(|known| Arc::ptr_eq(known, thing))
    }

    pub fn topmost(&self) -> Option<usize> {
        self.state.things.len().checked_sub(1)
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
        self.state
            .things
            .iter()
            .filter_map(|thing| match thing.what {
                What::Dot { number, .. } => Some(number),
                _ => None,
            })
            .max()
            .unwrap_or_default()
            + 1
    }

    pub fn pieces(&self) -> Vec<Piece> {
        self.grid
            .meeting(self.state.crop)
            .map(|tile| {
                let area = self.grid.area(tile);

                Piece {
                    at: Rect {
                        origin: vde_core::Point {
                            x: area.origin.x - self.state.crop.origin.x,
                            y: area.origin.y - self.state.crop.origin.y,
                        },
                        ..area
                    },
                    halvings: Arc::clone(&self.shown[tile]),
                }
            })
            .collect()
    }

    pub fn look_at(&mut self, area: Rect) {
        let area = area.shared_with(&self.grid.whole()).unwrap_or_default();

        self.state.crop = area;

        for step in self.done.iter_mut().chain(&mut self.undone) {
            step.other.crop = area;
        }
    }

    pub fn marked(&self) -> Vec<(Rect, Picture)> {
        let painted = self
            .state
            .things
            .iter()
            .flat_map(|thing| self.grid.meeting(thing.bounds));
        let wet = self
            .draft
            .iter()
            .flat_map(|draft| draft.wet.keys().copied());

        let tiles: BTreeSet<usize> = painted.chain(wet).collect();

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
            crop: self.state.crop,
            tiles,
        }
    }

    pub fn draw(&mut self, thing: Arc<Thing>) {
        if self
            .draft
            .as_ref()
            .is_some_and(|draft| !draft.thing.mark.looks_like(&thing.mark))
        {
            self.dry();
        }

        let mut draft = self.draft.take().unwrap_or_else(|| Draft {
            thing: Arc::clone(&thing),
            wet: BTreeMap::new(),
            cells: Cells::new(),
        });

        draft.thing = thing;

        match &draft.thing.mark {
            Mark::Pixelated { area, cell } => {
                let (area, cell) = (*area, *cell);

                self.coarsen(&mut draft, area, cell, Coarse::InSquares);
            }

            Mark::Blurred { area, cell } => {
                let (area, cell) = (*area, *cell);

                self.coarsen(&mut draft, area, cell, Coarse::Smoothly);
            }

            Mark::Painted(_) | Mark::Numbered(_) => self.paint(&mut draft),
        }

        self.draft = Some(draft);
    }

    pub fn commit(&mut self) -> bool {
        let Some(draft) = self.draft.take().filter(|draft| !draft.wet.is_empty()) else {
            self.put_down();
            return false;
        };

        for (tile, wet) in draft.wet {
            self.kept[tile] = wet.made;
        }

        let mut before = self.state.clone();

        if let Some(Lifted { place, thing }) = self.lifted.take() {
            before.things.insert(place.min(before.things.len()), thing);
        }

        self.state.things.push(draft.thing);
        self.step(before);
        true
    }

    pub fn drop_the_draft(&mut self) {
        self.dry();
        self.put_down();
    }

    pub fn lift(&mut self, place: usize) -> Option<Arc<Thing>> {
        self.drop_the_draft();

        if place >= self.state.things.len() {
            return None;
        }

        let thing = self.state.things.remove(place);

        self.paint_anew(self.grid.meeting(thing.bounds).collect());
        self.lifted = Some(Lifted {
            place,
            thing: Arc::clone(&thing),
        });
        Some(thing)
    }

    pub fn erase(&mut self, place: usize) {
        if self.lift(place).is_some()
            && let Some(Lifted { place, thing }) = self.lifted.take()
        {
            let mut before = self.state.clone();

            before.things.insert(place, thing);
            self.step(before);
        }
    }

    pub fn crop_to(&mut self, area: Rect) {
        self.drop_the_draft();

        let Some(area) = area.shared_with(&self.state.crop) else {
            return;
        };

        if area != self.state.crop {
            let before = self.state.clone();

            self.state.crop = area;
            self.step(before);
        }
    }

    pub fn undo(&mut self) {
        self.drop_the_draft();

        if let Some(mut step) = self.done.pop() {
            self.turn(&mut step.other);
            self.undone.push(step);
        }
    }

    pub fn redo(&mut self) {
        self.drop_the_draft();

        if let Some(mut step) = self.undone.pop() {
            self.turn(&mut step.other);
            self.done.push(step);
        }
    }

    fn dry(&mut self) {
        for (tile, wet) in self.draft.take().into_iter().flat_map(|draft| draft.wet) {
            self.shown[tile] = wet.before;
        }
    }

    fn put_down(&mut self) {
        if let Some(Lifted { place, thing }) = self.lifted.take() {
            let tiles = self.grid.meeting(thing.bounds).collect();

            self.state.things.insert(place, thing);
            self.paint_anew(tiles);
        }
    }

    fn step(&mut self, before: State) {
        self.stepped += 1;
        self.undone.clear();
        self.done.push(Step {
            number: self.stepped,
            other: before,
        });
    }

    fn turn(&mut self, other: &mut State) {
        mem::swap(&mut self.state, other);

        let is_in = |things: &[Arc<Thing>], thing: &Arc<Thing>| {
            things.iter().any(|known| Arc::ptr_eq(known, thing))
        };
        let (ours, theirs) = (&self.state.things, &other.things);

        let changed = ours
            .iter()
            .filter(|thing| !is_in(theirs, thing))
            .chain(theirs.iter().filter(|thing| !is_in(ours, thing)));
        let tiles = changed
            .flat_map(|thing| self.grid.meeting(thing.bounds))
            .collect();

        self.paint_anew(tiles);
    }

    fn paint_anew(&mut self, tiles: BTreeSet<usize>) {
        for tile in tiles {
            let area = self.grid.area(tile);
            let mut pixels = None;

            for thing in &self.state.things {
                if thing.bounds.shared_with(&area).is_some() {
                    let pixels = pixels.get_or_insert_with(|| Pixels::clone(&self.bare[tile]));

                    self.put_on(pixels, area, &thing.mark);
                }
            }

            self.kept[tile] = pixels.map_or_else(|| Arc::clone(&self.bare[tile]), Arc::new);
            self.shown[tile] = halvings(Pixels::clone(&self.kept[tile]));
        }
    }

    fn put_on(&self, pixels: &mut Pixels, within: Rect, mark: &Mark) {
        let coarse = match mark {
            Mark::Pixelated { area, cell } => Some((area, *cell, Coarse::InSquares)),
            Mark::Blurred { area, cell } => Some((area, *cell, Coarse::Smoothly)),
            Mark::Painted(_) | Mark::Numbered(_) => None,
        };

        if let Some((area, cell, coarse)) = coarse {
            if let Some(covered) = within.shared_with(area) {
                let mut cells = Cells::new();

                self.lay_coarsely(pixels, (within, covered), (cell, coarse), &mut cells);
            }

            return;
        }

        for layer in mark.layers() {
            let mut mask = vec![0; (within.size.width * within.size.height) as usize];

            for shape in &layer.shapes {
                shape.cover(within, &mut mask);
            }

            blend(pixels, &mask, layer.colour, layer.opacity);
        }
    }

    fn paint(&mut self, draft: &mut Draft) {
        let layers = draft.thing.mark.layers();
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

    fn coarsen(&mut self, draft: &mut Draft, area: Rect, cell: i32, coarse: Coarse) {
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
            let is_as_it_was = draft
                .wet
                .get(&tile)
                .is_some_and(|wet| matches!(wet.drawn, Drawn::Coarse(known) if known == covered));

            if is_as_it_was {
                continue;
            }

            let within = self.grid.area(tile);
            let mut pixels = Pixels::clone(&self.kept[tile]);

            self.lay_coarsely(
                &mut pixels,
                (within, covered),
                (cell, coarse),
                &mut draft.cells,
            );

            let before = draft
                .wet
                .remove(&tile)
                .map_or_else(|| Arc::clone(&self.shown[tile]), |wet| wet.before);

            draft.wet.insert(
                tile,
                Wet {
                    before,
                    made: Arc::new(pixels.clone()),
                    drawn: Drawn::Coarse(covered),
                },
            );
            self.shown[tile] = halvings(pixels);
        }
    }

    fn colour_of_the_cell(&self, place: (i32, i32), cell: i32, cells: &mut Cells) -> [u8; 4] {
        *cells
            .entry(place)
            .or_insert_with(|| self.average(cell_area(place, cell, self.grid.size)))
    }

    fn lay_coarsely(
        &self,
        pixels: &mut Pixels,
        (within, covered): (Rect, Rect),
        (cell, coarse): (i32, Coarse),
        cells: &mut Cells,
    ) {
        let size = self.grid.size;

        if coarse == Coarse::InSquares {
            for place in cells_of(covered, cell, size) {
                if let Some(part) = cell_area(place, cell, size).shared_with(&covered) {
                    fill(
                        pixels,
                        within,
                        part,
                        self.colour_of_the_cell(place, cell, cells),
                    );
                }
            }

            return;
        }

        let across: Vec<Between> = (covered.origin.x..covered.right())
            .map(|x| between_cells(x, cell, size.width))
            .collect();

        for y in covered.origin.y..covered.bottom() {
            let down = between_cells(y, cell, size.height);
            let row = &mut pixels.bytes.as_chunks_mut::<4>().0[row_of(within, covered, y)];

            for (pixel, along) in row.iter_mut().zip(&across) {
                let corners = [
                    (along.lower, down.lower),
                    (along.upper, down.lower),
                    (along.lower, down.upper),
                    (along.upper, down.upper),
                ]
                .map(|place| self.colour_of_the_cell(place, cell, cells));

                *pixel = mixed_between(corners, along.share, down.share);
            }
        }
    }

    fn average(&self, area: Rect) -> [u8; 4] {
        let mut sums = [0_u64; 4];

        for tile in self.grid.meeting(area) {
            let within = self.grid.area(tile);
            let Some(part) = within.shared_with(&area) else {
                continue;
            };
            let below = &self.bare[tile];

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

fn between_cells(at: i32, cell: i32, length: i32) -> Between {
    let last = cells_in(length, cell) - 1;
    let doubled_middle = |place: i32| {
        let to = if place < last {
            (place + 1) * cell
        } else {
            length
        };

        place * cell + to
    };
    let doubled = 2 * at + 1;
    let mut lower = (at / cell.max(1)).min(last);

    if lower > 0 && doubled_middle(lower) > doubled {
        lower -= 1;
    }

    if lower == last || doubled <= doubled_middle(lower) {
        return Between {
            lower,
            upper: lower,
            share: 0,
        };
    }

    let (from, to) = (doubled_middle(lower), doubled_middle(lower + 1));

    Between {
        lower,
        upper: lower + 1,
        share: ((doubled - from).min(to - from) * 256 / (to - from).max(1)) as u32,
    }
}

fn mixed_between(corners: [[u8; 4]; 4], across: u32, down: u32) -> [u8; 4] {
    let [first, second, third, fourth] = corners;

    std::array::from_fn(|part| {
        let mixed =
            |one: u8, other: u8| u32::from(one) * (256 - across) + u32::from(other) * across;
        let sum = mixed(first[part], second[part]) * (256 - down)
            + mixed(third[part], fourth[part]) * down;

        ((sum + 32768) >> 16) as u8
    })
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
    use std::sync::Arc;

    use vde_core::{Pixels, Rect, Rgb, Size};
    use vde_toolkit::{
        config::{Backing, Filling, Stroked},
        render::Fonts,
    };

    use super::{Board, tiled};
    use crate::{
        marks::{At, Brush, Tool},
        things::{Thing, What},
    };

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
            filling: Filling::Outline,
            is_rounded: false,
            is_dashed: false,
            letters: 24,
            is_bold: true,
            backing: Backing::None,
            unit: 1.0,
        }
    }

    fn mark(tool: Tool, points: &[(f32, f32)]) -> Arc<Thing> {
        let points: Vec<At> = points.iter().map(|&(x, y)| At::new(x, y)).collect();

        Thing::of(brush(tool), What::Along(points), &mut Fonts::default()).unwrap()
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
    fn what_was_drawn_is_lifted_moved_and_erased_and_what_lay_below_is_as_it_was() {
        let mut board = board();
        let line = mark(Tool::Line, &[(10.0, 10.0), (300.0, 10.0)]);
        let boxed = mark(Tool::Box, &[(50.0, 2.0), (200.0, 100.0)]);

        board.draw(boxed);
        board.commit();

        let only_the_box = board.flat().pixels();

        board.draw(line);
        board.commit();

        let both = board.flat().pixels();

        assert_eq!(board.thing_at(At::new(250.0, 12.0), 4.0), Some(1));
        assert_eq!(board.thing_at(At::new(125.0, 50.0), 4.0), None);

        let lifted = board.lift(1).unwrap();

        assert_eq!(board.flat().pixels(), only_the_box);

        board.draw(Arc::clone(&lifted));

        assert_eq!(board.flat().pixels(), both);

        let moved = lifted.moved((0.0, 200.0), &mut Fonts::default()).unwrap();

        board.draw(moved);
        board.commit();

        assert_eq!(board.thing_at(At::new(250.0, 212.0), 4.0), Some(1));
        assert_eq!(board.thing_at(At::new(250.0, 12.0), 4.0), None);

        board.undo();

        assert_eq!(board.flat().pixels(), both);

        board.lift(0);
        board.drop_the_draft();

        assert_eq!(board.flat().pixels(), both);

        board.erase(1);

        assert_eq!(board.flat().pixels(), only_the_box);

        board.undo();

        assert_eq!(board.flat().pixels(), both);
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
    fn what_is_blurred_keeps_nothing_finer_than_the_squares_and_changes_smoothly() {
        let marked = |fill: u8, at_once: bool| {
            let mut pixels = striped(SIZE);
            let secret = |x: i32, y: i32| (120..360).contains(&x) && (80..240).contains(&y);

            for (place, pixel) in pixels.bytes.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (x, y) = (place as i32 % SIZE.width, place as i32 / SIZE.width);

                if secret(x, y) {
                    let ink = if (x + y) % 2 == 0 { fill } else { 255 - fill };

                    *pixel = [ink, ink, ink, 255];
                }
            }

            let mut board = Board::new(SIZE, tiled(&pixels));

            if !at_once {
                board.draw(mark(Tool::Blur, &[(100.0, 60.0), (200.0, 120.0)]));
            }

            board.draw(mark(Tool::Blur, &[(100.0, 60.0), (400.0, 260.0)]));
            board.commit();
            board.flat().pixels()
        };
        let blurred = marked(0, true);

        assert_eq!(blurred, marked(255, true));
        assert_eq!(blurred, marked(0, false));

        for x in 101..399 {
            let [before, here] = [x - 1, x].map(|x| at(&blurred, x, 150)[0]);

            assert!(before.abs_diff(here) <= 8, "{x}: {before} {here}");
        }

        assert_eq!(at(&blurred, 99, 60), at(&striped(SIZE), 99, 60));
        assert_eq!(at(&blurred, 100, 59), at(&striped(SIZE), 100, 59));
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
        let mut fonts = Fonts::default();

        for _ in 0..2 {
            let number = board.next_number();
            let what = What::Dot {
                at: At::new(50.0, 50.0),
                number,
            };

            board.draw(Thing::of(brush(Tool::Number), what, &mut fonts).unwrap());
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
