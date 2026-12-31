use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use parking_lot::{Condvar, Mutex};
use vde_core::{Picture, Pixels, Rect, Size};
use vde_picture::{Grid, Looked, Side};
use vde_toolkit::Piece;

const HANDS: usize = 2;
const LEAST_LONG: i32 = 2048;

#[derive(Clone, Debug)]
pub struct Shown {
    pub size: Size,
    pub is_see_through: bool,
    pub is_moving: bool,
    pub grid: Option<Grid>,
    pub is_only_looked_at: bool,
    pub halvings: Arc<[Picture]>,
}

#[derive(Clone, Debug)]
pub enum Held {
    Shown(Shown),
    Broken,
}

#[derive(Clone, Debug)]
pub enum Told {
    Held(PathBuf),
    Closer(PathBuf),
}

#[derive(Debug, PartialEq, Eq)]
enum Job {
    Whole(PathBuf),
    Small(PathBuf),
}

#[derive(Debug, Default)]
struct Plan {
    wanted: Vec<PathBuf>,
    held: HashMap<PathBuf, Held>,
    in_hand: HashSet<PathBuf>,
    being_written: HashSet<PathBuf>,
    closer: Option<(PathBuf, Vec<Piece>)>,
    changes: u64,
    is_over: bool,
}

#[derive(Debug, Default)]
pub struct Loader(Arc<(Mutex<Plan>, Condvar)>);

impl Shown {
    pub fn scale(&self) -> f32 {
        self.halvings.first().map_or(1.0, |largest| {
            largest.size.width as f32 / self.size.width.max(1) as f32
        })
    }

    pub fn piece(&self) -> Piece {
        Piece {
            at: Rect {
                origin: vde_core::Point::default(),
                size: self.size,
            },
            halvings: Arc::clone(&self.halvings),
        }
    }

    fn turned(&self, side: Side) -> Self {
        let halvings: Arc<[Picture]> = self
            .halvings
            .iter()
            .map(|level| side.applied(level).into())
            .collect();

        Self {
            size: Size {
                width: self.size.height,
                height: self.size.width,
            },
            grid: self.grid.map(|grid| grid.turned(side)),
            halvings,
            ..self.clone()
        }
    }

    fn is_whole(&self) -> bool {
        self.halvings
            .first()
            .is_none_or(|largest| largest.size == self.size)
    }
}

impl Plan {
    fn next(&self) -> Option<Job> {
        let (shown, around) = self.wanted.split_first()?;
        let is_free =
            |path: &&PathBuf| !self.in_hand.contains(*path) && !self.being_written.contains(*path);
        let has_closer = |path: &Path| {
            self.closer
                .as_ref()
                .is_some_and(|(closer, _)| closer == path)
        };

        let wants_the_whole = match self.held.get(shown) {
            None => true,
            Some(Held::Shown(held)) => !held.is_whole() && !has_closer(shown),
            Some(Held::Broken) => false,
        };

        if wants_the_whole && is_free(&shown) {
            return Some(Job::Whole(shown.clone()));
        }

        around
            .iter()
            .filter(is_free)
            .find(|path| !self.held.contains_key(*path))
            .cloned()
            .map(Job::Small)
    }

    fn wants(&self, path: &Path) -> bool {
        self.wanted.iter().any(|wanted| wanted == path)
    }

    fn shows(&self, path: &Path) -> bool {
        self.wanted.first().is_some_and(|shown| shown == path)
    }
}

impl Loader {
    pub fn begin(&self, told: impl Fn(Told) -> bool + Clone + Send + 'static) {
        for _ in 0..HANDS {
            let (plan, told) = (Arc::clone(&self.0), told.clone());

            thread::spawn(move || work(&plan, &told));
        }
    }

    pub fn want(&self, wanted: Vec<PathBuf>) {
        let (plan, changed) = &*self.0;
        let mut plan = plan.lock();

        plan.held.retain(|path, _| wanted.contains(path));

        if let Some((path, _)) = &plan.closer
            && wanted.first() != Some(path)
        {
            plan.closer = None;
        }

        plan.wanted = wanted;
        drop(plan);
        changed.notify_all();
    }

    pub fn forget(&self, path: &Path) {
        let (plan, changed) = &*self.0;
        let mut plan = plan.lock();

        plan.changes += 1;
        plan.held.remove(path);
        plan.closer.take_if(|(closer, _)| closer == path);
        drop(plan);
        changed.notify_all();
    }

    pub fn is_being_turned(&self, path: &Path, side: Side) {
        let mut plan = self.0.0.lock();

        plan.changes += 1;
        plan.being_written.insert(path.to_path_buf());
        plan.closer.take_if(|(closer, _)| closer == path);

        if let Some(Held::Shown(shown)) = plan.held.get_mut(path) {
            *shown = shown.turned(side);
        }
    }

    pub fn is_written(&self, path: &Path) {
        self.0.0.lock().being_written.remove(path);
        self.0.1.notify_all();
    }

    pub fn held(&self, path: &Path) -> Option<Held> {
        self.0.0.lock().held.get(path).cloned()
    }

    pub fn closer(&self, path: &Path) -> Option<Vec<Piece>> {
        self.0
            .0
            .lock()
            .closer
            .as_ref()
            .filter(|(closer, _)| closer == path)
            .map(|(_, pieces)| pieces.clone())
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.0.0.lock().is_over = true;
        self.0.1.notify_all();
    }
}

fn work(shared: &(Mutex<Plan>, Condvar), told: &impl Fn(Told) -> bool) {
    let (plan, changed) = shared;

    loop {
        let (job, before) = {
            let mut plan = plan.lock();

            loop {
                if plan.is_over {
                    return;
                }

                if let Some(job) = plan.next() {
                    let (Job::Whole(path) | Job::Small(path)) = &job;

                    plan.in_hand.insert(path.clone());
                    break (job, plan.changes);
                }

                changed.wait(&mut plan);
            }
        };

        let (Job::Whole(path) | Job::Small(path)) = &job;

        do_the(&job, path, before, plan, told);
        plan.lock().in_hand.remove(path);
        changed.notify_all();
    }
}

fn do_the(job: &Job, path: &Path, before: u64, plan: &Mutex<Plan>, told: &impl Fn(Told) -> bool) {
    const SIDE_OF_A_DRAWING: u32 = 2048;

    let looked = vde_picture::look(path, SIDE_OF_A_DRAWING);
    let Ok(Looked {
        pixels,
        is_moving,
        grid,
        is_only_looked_at,
    }) = looked
    else {
        if hold(plan, path, before, Held::Broken) {
            told(Told::Held(path.to_path_buf()));
        }

        return;
    };

    let levels = halvings(pixels);
    let left_out = levels
        .iter()
        .take_while(|level| {
            let Size { width, height } = level.size;

            !is_moving && width.max(height) >= 2 * LEAST_LONG
        })
        .count()
        .min(levels.len() - 1);
    let shown = Shown {
        size: levels[0].size,
        is_see_through: !levels[levels.len() - 1].is_opaque(),
        is_moving,
        grid,
        is_only_looked_at,
        halvings: levels[left_out..].iter().cloned().collect(),
    };
    let is_whole = left_out == 0;
    let is_new = {
        let is_held = matches!(plan.lock().held.get(path), Some(Held::Shown(_)));

        !is_held && hold(plan, path, before, Held::Shown(shown))
    };

    if is_new {
        told(Told::Held(path.to_path_buf()));
    }

    if is_whole || matches!(job, Job::Small(_)) || !plan.lock().shows(path) {
        return;
    }

    let pieces = cut_up(&levels[..=left_out]);
    let mut plan = plan.lock();

    if plan.shows(path) && plan.changes == before {
        plan.closer = Some((path.to_path_buf(), pieces));
        drop(plan);
        told(Told::Closer(path.to_path_buf()));
    }
}

fn hold(plan: &Mutex<Plan>, path: &Path, before: u64, held: Held) -> bool {
    let mut plan = plan.lock();
    let is_wanted = plan.wants(path) && plan.changes == before;

    if is_wanted {
        plan.held.insert(path.to_path_buf(), held);
    }

    is_wanted
}

pub fn halvings(pixels: Pixels) -> Vec<Picture> {
    const SHORT_ENOUGH: i32 = 256;

    let mut all = Vec::new();
    let mut level = pixels;

    while level.size.width.max(level.size.height) > SHORT_ENOUGH {
        let half = level.halved();

        all.push(Picture::from(std::mem::replace(&mut level, half)));
    }

    all.push(level.into());
    all
}

fn cut_up(levels: &[Picture]) -> Vec<Piece> {
    const SIDE: i32 = 512;

    let whole = levels[0].size;
    let along = |length: i32| (0..length).step_by(SIDE as usize);

    along(whole.height)
        .flat_map(|y| along(whole.width).map(move |x| (x, y)))
        .map(|(x, y)| {
            let at = Rect::new(x, y, SIDE.min(whole.width - x), SIDE.min(whole.height - y));
            let halvings = levels
                .iter()
                .enumerate()
                .map(|(halved, level)| level.cut(halved_so_often(at, halved, level.size)).into())
                .collect();

            Piece { at, halvings }
        })
        .collect()
}

fn halved_so_often(at: Rect, halved: usize, within: Size) -> Rect {
    let (left, top) = (at.origin.x >> halved, at.origin.y >> halved);
    let up = |edge: i32| (edge + (1 << halved) - 1) >> halved;
    let (right, bottom) = (
        up(at.right()).min(within.width),
        up(at.bottom()).min(within.height),
    );

    Rect::new(left, top, right - left, bottom - top)
}

#[cfg(test)]
mod tests {
    use std::{
        path::PathBuf,
        sync::mpsc::{Receiver, channel},
        time::Duration,
    };

    use vde_core::Size;

    use super::{Held, Job, LEAST_LONG, Loader, Plan, Told, cut_up, halvings};
    use crate::scratch::Scratch;

    fn loader() -> (Loader, Receiver<Told>) {
        let (says, heard) = channel();

        let loader = Loader::default();

        loader.begin(move |told| says.send(told).is_ok());
        (loader, heard)
    }

    fn next(heard: &Receiver<Told>) -> Told {
        heard.recv_timeout(Duration::from_secs(20)).unwrap()
    }

    #[test]
    fn a_large_picture_is_there_small_first_and_then_piece_by_piece() {
        let scratch = Scratch::new("large");
        let path = scratch.picture("large.png", (2 * LEAST_LONG + 100, 700));

        let (loader, heard) = loader();

        loader.want(vec![path.clone()]);

        assert!(matches!(next(&heard), Told::Held(_)));

        let Some(Held::Shown(shown)) = loader.held(&path) else {
            panic!("nothing is shown");
        };

        assert_eq!(
            shown.size,
            Size {
                width: 2 * LEAST_LONG + 100,
                height: 700
            }
        );
        assert!((shown.scale() - 0.5).abs() < 0.001);
        assert!(!shown.is_see_through);

        assert!(matches!(next(&heard), Told::Closer(told) if told == path));

        let pieces = loader.closer(&path).unwrap();

        assert_eq!(pieces.len(), 9 * 2);
        assert_eq!(pieces[0].halvings.len(), 2);
        assert_eq!(pieces[0].halvings[0].size, pieces[0].at.size);
    }

    #[test]
    fn what_lies_beside_is_held_ready_and_let_go_when_it_is_far() {
        let scratch = Scratch::new("beside");
        let all: Vec<PathBuf> = ["a.png", "b.png", "c.png"]
            .map(|name| scratch.picture(name, (40, 30)))
            .into();

        let (loader, heard) = loader();

        loader.want(all[..2].to_vec());
        next(&heard);
        next(&heard);

        assert!(all[..2].iter().all(|path| loader.held(path).is_some()));

        loader.want(all[2..].to_vec());
        next(&heard);

        assert!(all[..2].iter().all(|path| loader.held(path).is_none()));
        assert!(loader.held(&all[2]).is_some());
        assert!(loader.closer(&all[2]).is_none());
    }

    #[test]
    fn what_is_no_picture_is_told_to_be_broken() {
        let scratch = Scratch::new("broken");
        let path = scratch.at("broken.png");

        std::fs::write(&path, "no picture").unwrap();

        let (loader, heard) = loader();

        loader.want(vec![path.clone()]);
        next(&heard);

        assert!(matches!(loader.held(&path), Some(Held::Broken)));
    }

    #[test]
    fn what_is_shown_comes_before_what_lies_beside_it() {
        let paths = ["a", "b", "c"].map(PathBuf::from);
        let mut plan = Plan {
            wanted: paths.to_vec(),
            ..Plan::default()
        };

        assert_eq!(plan.next(), Some(Job::Whole(paths[0].clone())));

        plan.in_hand.insert(paths[0].clone());

        assert_eq!(plan.next(), Some(Job::Small(paths[1].clone())));

        plan.held.insert(paths[1].clone(), Held::Broken);

        assert_eq!(plan.next(), Some(Job::Small(paths[2].clone())));
    }

    #[test]
    fn pieces_of_every_halving_lie_where_they_lie_in_the_whole() {
        let size = Size {
            width: 1301,
            height: 523,
        };
        let numbered = vde_core::Pixels {
            size,
            bytes: (0..size.height)
                .flat_map(|y| {
                    (0..size.width).flat_map(move |x| [(x / 8) as u8, (y / 8) as u8, 0, 255])
                })
                .collect(),
        };
        let levels = halvings(numbered);
        let pieces = cut_up(&levels[..3]);

        assert_eq!(pieces.len(), 3 * 2);

        for piece in &pieces {
            for (halved, part) in piece.halvings.iter().enumerate() {
                let (x, y) = (piece.at.origin.x >> halved, piece.at.origin.y >> halved);
                let level = &levels[halved];
                let at = ((y * level.size.width + x) * 4) as usize;

                assert_eq!(part.bytes[..4], level.bytes[at..at + 4]);
            }
        }
    }

    #[test]
    fn a_picture_is_turned_at_once_and_read_again_once_its_file_is_written() {
        let scratch = Scratch::new("turned");
        let path = scratch.picture("wide.png", (2 * LEAST_LONG + 100, 300));

        let (loader, heard) = loader();

        loader.want(vec![path.clone()]);
        next(&heard);
        next(&heard);

        loader.is_being_turned(&path, vde_picture::Side::Right);

        let Some(Held::Shown(shown)) = loader.held(&path) else {
            panic!("nothing is shown");
        };

        assert_eq!(shown.size.height, 2 * LEAST_LONG + 100);
        assert_eq!(shown.halvings[0].size.height, LEAST_LONG + 50);
        assert!(loader.closer(&path).is_none());

        vde_picture::turn_the_file(&path, vde_picture::Side::Right).unwrap();
        loader.is_written(&path);

        assert!(matches!(next(&heard), Told::Closer(_)));

        let pieces = loader.closer(&path).unwrap();
        let bottom = pieces.iter().map(|piece| piece.at.bottom()).max();

        assert_eq!(bottom, Some(2 * LEAST_LONG + 100));
    }
}
