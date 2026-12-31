use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use parking_lot::{Condvar, Mutex};
use vde_core::{Picture, Pixels, Rect, Size};

const HANDS: usize = 2;
const FINER: u32 = 2;

pub const SIDE: f32 = 52.0;

#[derive(Debug, Default)]
struct Asked {
    wanted: Vec<PathBuf>,
    in_hand: HashSet<PathBuf>,
    is_over: bool,
}

#[derive(Debug, Default)]
pub struct Thumbs {
    asked: Arc<(Mutex<Asked>, Condvar)>,
    known: RefCell<HashMap<PathBuf, Option<Picture>>>,
}

impl Thumbs {
    pub fn begin(&self, told: impl Fn(PathBuf, Option<Picture>) -> bool + Clone + Send + 'static) {
        for _ in 0..HANDS {
            let (asked, told) = (Arc::clone(&self.asked), told.clone());

            thread::spawn(move || work(&asked, &told));
        }
    }

    pub fn of(&self, path: &Path) -> Option<Picture> {
        self.known.borrow().get(path).cloned().flatten()
    }

    pub fn want(&self, nearest_first: impl Iterator<Item = PathBuf>) {
        let known = self.known.borrow();
        let wanted: Vec<PathBuf> = nearest_first
            .filter(|path| !known.contains_key(path))
            .collect();

        self.asked.0.lock().wanted = wanted;
        self.asked.1.notify_all();
    }

    pub fn learn(&self, path: PathBuf, picture: Option<Picture>) {
        const MOST: usize = 2000;

        let mut known = self.known.borrow_mut();

        if known.len() >= MOST {
            known.clear();
        }

        known.insert(path, picture);
    }

    pub fn forget(&self, path: &Path) {
        self.known.borrow_mut().remove(path);
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        self.asked.0.lock().is_over = true;
        self.asked.1.notify_all();
    }
}

fn work(
    (asked, changed): &(Mutex<Asked>, Condvar),
    told: &impl Fn(PathBuf, Option<Picture>) -> bool,
) {
    loop {
        let path = {
            let mut asked = asked.lock();

            loop {
                if asked.is_over {
                    return;
                }

                let next = asked
                    .wanted
                    .iter()
                    .position(|path| !asked.in_hand.contains(path));

                if let Some(next) = next {
                    let path = asked.wanted.remove(next);

                    asked.in_hand.insert(path.clone());
                    break path;
                }

                changed.wait(&mut asked);
            }
        };

        let is_heard = told(path.clone(), drawn(&path).map(Picture::from));

        asked.lock().in_hand.remove(&path);

        if !is_heard {
            return;
        }
    }
}

fn drawn(path: &Path) -> Option<Pixels> {
    const LARGE_ENOUGH: u32 = 160;

    let whole = vde_picture::preview(path, LARGE_ENOUGH, true)
        .or_else(|_| vde_picture::preview(path, LARGE_ENOUGH, false))
        .ok()?;

    Some(rounded(squared(&whole, (SIDE as u32 * FINER) as i32)))
}

fn squared(whole: &Pixels, side: i32) -> Pixels {
    let Size { width, height } = whole.size;
    let shorter = width.min(height);
    let middle = whole.cut(Rect::new(
        (width - shorter) / 2,
        (height - shorter) / 2,
        shorter,
        shorter,
    ));

    if shorter <= side {
        return middle;
    }

    let mut square = Pixels::clear(Size {
        width: side,
        height: side,
    });
    let from = middle.bytes.as_chunks::<4>().0;
    let step = shorter as f32 / side as f32;

    for (place, to) in square.bytes.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let across = |place: i32| {
            let at = ((place as f32 + 0.5) * step - 0.5).max(0.0);
            let first = at as i32;

            (first, (first + 1).min(shorter - 1), at - first as f32)
        };
        let (left, right, aside) = across(place as i32 % side);
        let (upper, lower, below) = across(place as i32 / side);
        let at = |x: i32, y: i32, part: usize| f32::from(from[(y * shorter + x) as usize][part]);

        *to = std::array::from_fn(|part| {
            let mixed = |one: f32, other: f32, share: f32| one + (other - one) * share;
            let above = mixed(at(left, upper, part), at(right, upper, part), aside);
            let under = mixed(at(left, lower, part), at(right, lower, part), aside);

            mixed(above, under, below).round() as u8
        });
    }

    square
}

fn rounded(mut square: Pixels) -> Pixels {
    const ROUND: f32 = 6.0 / SIDE;

    let side = square.size.width;
    let radius = side as f32 * ROUND;

    for (place, pixel) in square.bytes.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let beyond = |at: i32| {
            let at = at as f32 + 0.5;

            (radius - at).max(at - (side as f32 - radius)).max(0.0)
        };
        let (across, down) = (beyond(place as i32 % side), beyond(place as i32 / side));
        let share = (radius - across.hypot(down) + 0.5).clamp(0.0, 1.0);

        if share < 1.0 {
            *pixel = pixel.map(|part| (f32::from(part) * share).round() as u8);
        }
    }

    square
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc::channel, time::Duration};

    use super::Thumbs;
    use crate::scratch::Scratch;

    #[test]
    fn a_small_picture_is_a_square_with_round_corners() {
        let scratch = Scratch::new("thumbs");
        let path = scratch.picture("wide.png", (400, 200));

        let (says, heard) = channel();
        let thumbs = Thumbs::default();

        thumbs.begin(move |path, picture| says.send((path, picture)).is_ok());
        thumbs.want([path.clone()].into_iter());

        let (told, picture) = heard.recv_timeout(Duration::from_secs(20)).unwrap();
        let picture = picture.unwrap();
        let alpha = |x: i32, y: i32| picture.bytes[((y * picture.size.width + x) * 4 + 3) as usize];

        assert_eq!(told, path);
        assert_eq!(picture.size.width, picture.size.height);
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(picture.size.width / 2, picture.size.width / 2), 255);

        thumbs.learn(told, Some(picture));

        assert!(thumbs.of(&path).is_some());
    }
}
