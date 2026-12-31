use std::time::Duration;

use vde_core::{Rect, Scale};
use vde_render::Glass;

const MOST: f64 = 16.0;
const LASTS: Duration = Duration::from_millis(180);

#[derive(Clone, Copy, Debug, Default)]
struct Glide {
    from: f64,
    to: f64,
    began: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Looked {
    pub enlarges: f64,
    pub at: (f64, f64),
    pub toward: (f64, f64),
}

#[derive(Debug, Default)]
pub struct Lens {
    doublings: Glide,
    is_at_once: bool,
    pointer: Option<(f64, f64)>,
    caret: Option<(f64, f64)>,
    follows_the_caret: bool,
    is_looked_through: bool,
    away: [Glide; 2],
}

impl Looked {
    pub fn glass_on(self, screen: Rect, scale: Scale) -> Option<Glass> {
        let start = [screen.origin.x, screen.origin.y].map(f64::from);
        let size = [screen.size.width, screen.size.height].map(f64::from);
        let toward = [self.toward.0 - start[0], self.toward.1 - start[1]];
        let is_on_it = toward
            .into_iter()
            .zip(size)
            .all(|(place, size)| (0.0..size).contains(&place));

        is_on_it.then(|| {
            let from = |place: f64, size: f64| {
                let seen_first = place.clamp(0.0, size) * (1.0 - self.enlarges.recip());

                (seen_first * scale.factor()) as f32
            };

            Glass {
                enlarges: self.enlarges as f32,
                from: [
                    from(self.at.0 - start[0], size[0]),
                    from(self.at.1 - start[1], size[1]),
                ],
            }
        })
    }
}

impl Glide {
    fn at(self, now: Duration) -> f64 {
        let share = now.saturating_sub(self.began).as_secs_f64() / LASTS.as_secs_f64();
        let left = (1.0 - share.min(1.0)).powi(3);

        self.to + (self.from - self.to) * left
    }

    fn turns_to(&mut self, to: f64, now: Duration, is_at_once: bool) {
        *self = Self {
            from: if is_at_once { to } else { self.at(now) },
            to,
            began: now,
        };
    }

    fn is_over(self, now: Duration) -> bool {
        self.from == self.to || self.began + LASTS <= now
    }
}

impl Lens {
    pub const fn moves_at_once(&mut self, is_at_once: bool) {
        self.is_at_once = is_at_once;
    }

    pub fn enlarges_by(&mut self, times: f64, now: Duration) {
        self.enlarges_to(self.doublings.to + times.log2(), now, self.is_at_once);
    }

    pub fn follows_a_finger(&mut self, times: f64, now: Duration) {
        self.enlarges_to(self.doublings.to + times.log2(), now, true);
    }

    pub fn shows_the_usual_size(&mut self, now: Duration) {
        self.enlarges_to(0.0, now, self.is_at_once);
    }

    fn enlarges_to(&mut self, doublings: f64, now: Duration, is_at_once: bool) {
        const HARDLY_ANY: f64 = 0.02;

        let doublings = doublings.min(MOST.log2());
        let doublings = if doublings < HARDLY_ANY {
            0.0
        } else {
            doublings
        };

        self.doublings.turns_to(doublings, now, is_at_once);
    }

    pub fn is_needed(&self, now: Duration) -> bool {
        self.doublings.to > 0.0 || !self.doublings.is_over(now)
    }

    pub fn is_gliding(&self, now: Duration) -> bool {
        let glides = [self.doublings, self.away[0], self.away[1]];

        self.is_needed(now) && glides.into_iter().any(|glide| !glide.is_over(now))
    }

    pub fn looks(
        &mut self,
        pointer: Option<(f64, f64)>,
        caret: Option<(f64, f64)>,
        now: Duration,
    ) -> Option<Looked> {
        let was_at = self.looks_toward();

        let has_the_pointer_moved = self.pointer != pointer;
        let has_the_caret_moved = self.is_looked_through && caret.is_some() && self.caret != caret;

        self.pointer = pointer;
        self.caret = caret;
        self.is_looked_through = self.is_needed(now);

        if !self.is_looked_through {
            self.follows_the_caret = false;
            self.away = [Glide::default(); 2];
            return None;
        }

        let follows_the_caret = caret.is_some()
            && !has_the_pointer_moved
            && (has_the_caret_moved || self.follows_the_caret);
        let jumps =
            follows_the_caret && has_the_caret_moved || follows_the_caret != self.follows_the_caret;

        self.follows_the_caret = follows_the_caret;

        let toward = self.looks_toward()?;

        if let Some(was_at) = was_at.filter(|_| jumps && !self.is_at_once) {
            let gone = [was_at.0 - toward.0, was_at.1 - toward.1];

            for (away, gone) in self.away.iter_mut().zip(gone) {
                *away = Glide {
                    from: away.at(now) + gone,
                    to: 0.0,
                    began: now,
                };
            }
        }

        let [across, down] = self.away.map(|away| away.at(now));

        Some(Looked {
            enlarges: self.doublings.at(now).exp2(),
            at: (toward.0 + across, toward.1 + down),
            toward,
        })
    }

    fn looks_toward(&self) -> Option<(f64, f64)> {
        self.caret
            .filter(|_| self.follows_the_caret)
            .or(self.pointer)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use vde_core::{Rect, Scale};

    use super::{LASTS, Lens, Looked, MOST};

    const POINTER: Option<(f64, f64)> = Some((100.0, 50.0));

    fn after(share: u32) -> Duration {
        LASTS * share
    }

    #[test]
    fn it_grows_smoothly_to_a_limit_and_is_gone_at_the_usual_size() {
        let mut lens = Lens::default();

        assert_eq!(lens.looks(POINTER, None, after(0)), None);

        lens.enlarges_by(2.0, after(0));

        let halfway = lens.looks(POINTER, None, LASTS / 2).unwrap().enlarges;

        assert!(halfway > 1.0 && halfway < 2.0, "{halfway}");
        assert!(lens.is_gliding(LASTS / 2));
        assert!(!lens.is_gliding(after(1)));
        assert_eq!(lens.looks(POINTER, None, after(1)).unwrap().enlarges, 2.0);

        lens.enlarges_by(100.0, after(1));

        let largest = lens.looks(POINTER, None, after(2)).unwrap().enlarges;

        assert!((largest - MOST).abs() < 1e-9, "{largest}");

        lens.shows_the_usual_size(after(2));

        assert!(lens.looks(POINTER, None, after(2)).is_some());
        assert_eq!(lens.looks(POINTER, None, after(3)), None);
        assert!(!lens.is_gliding(after(3)));
    }

    #[test]
    fn it_stands_where_the_pointer_is_without_delay() {
        let mut lens = Lens::default();

        lens.enlarges_by(2.0, after(0));

        assert_eq!(
            lens.looks(POINTER, None, after(1)).unwrap().at,
            (100.0, 50.0)
        );
        assert_eq!(
            lens.looks(Some((300.0, 80.0)), None, after(1)).unwrap().at,
            (300.0, 80.0)
        );
    }

    #[test]
    fn what_it_stands_over_is_seen_where_it_lies_and_the_edges_are_reached() {
        let screen = Rect::new(1000, 0, 800, 600);
        let over = |at| Looked {
            enlarges: 4.0,
            at,
            toward: at,
        };

        let glass = |at| over(at).glass_on(screen, Scale::nearest(1.0).unwrap());

        assert_eq!(glass((1000.0, 0.0)).unwrap().from, [0.0, 0.0]);
        assert_eq!(glass((1400.0, 300.0)).unwrap().from, [300.0, 225.0]);
        assert!(glass((900.0, 300.0)).is_none());
        assert!(glass((1800.0, 300.0)).is_none());
    }

    #[test]
    fn it_goes_over_to_what_is_written_and_back_when_the_pointer_moves() {
        let mut lens = Lens::default();
        let caret = Some((500.0, 400.0));

        lens.enlarges_by(2.0, after(0));
        lens.looks(POINTER, None, after(1));

        let first = lens.looks(POINTER, caret, after(1)).unwrap();

        assert_eq!(first.at, (100.0, 50.0));
        assert_eq!(first.toward, (500.0, 400.0));
        assert_eq!(
            lens.looks(POINTER, caret, after(2)).unwrap().at,
            (500.0, 400.0)
        );

        let back = lens.looks(Some((110.0, 50.0)), caret, after(2)).unwrap();

        assert_eq!(back.toward, (110.0, 50.0));
        assert_eq!(back.at, (500.0, 400.0));
        assert_eq!(
            lens.looks(Some((110.0, 50.0)), caret, after(3)).unwrap().at,
            (110.0, 50.0)
        );
    }

    #[test]
    fn who_wants_nothing_to_move_sees_it_at_once() {
        let mut lens = Lens::default();

        lens.moves_at_once(true);
        lens.enlarges_by(2.0, after(0));

        assert!(!lens.is_gliding(after(0)));
        assert_eq!(lens.looks(POINTER, None, after(0)).unwrap().enlarges, 2.0);
    }
}
