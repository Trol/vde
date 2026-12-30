use std::time::{Duration, Instant};

use vde_wayland::Touched;

const HELD_AFTER: Duration = Duration::from_millis(500);
const MOVES_AFTER: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Finger {
    Down { x: f64, y: f64, at: u32 },
    Moved { x: f64, y: f64, down: f64 },
    Tapped { x: f64, y: f64, at: u32 },
    Held { x: f64, y: f64 },
    Lifted,
    Cancelled,
}

#[derive(Clone, Copy, Debug)]
struct Touching {
    id: i32,
    from: (f64, f64),
    last: (f64, f64),
    at: u32,
    holds_at: Option<Instant>,
    has_moved: bool,
}

#[derive(Debug, Default)]
pub struct Touch {
    touching: Option<Touching>,
}

impl Touch {
    pub fn until(&self) -> Option<Instant> {
        self.touching?.holds_at
    }

    pub fn rested(&mut self, now: Instant) -> Option<Finger> {
        let touching = self.touching.as_mut()?;

        touching.holds_at.take_if(|at| *at <= now).map(|_| {
            let (x, y) = touching.last;

            touching.has_moved = true;
            Finger::Held { x, y }
        })
    }

    pub fn felt(&mut self, touched: Touched, now: Instant) -> Option<Finger> {
        match touched {
            Touched::Down { id, x, y, at } if self.touching.is_none() => {
                self.touching = Some(Touching {
                    id,
                    from: (x, y),
                    last: (x, y),
                    at,
                    holds_at: Some(now + HELD_AFTER),
                    has_moved: false,
                });
                Some(Finger::Down { x, y, at })
            }

            Touched::Moved { id, x, y } => {
                let touching = self.touching.as_mut().filter(|finger| finger.id == id)?;
                let (left, top) = touching.from;

                touching.has_moved |= (x - left).hypot(y - top) > MOVES_AFTER;

                if !touching.has_moved {
                    return None;
                }

                let (_, before) = std::mem::replace(&mut touching.last, (x, y));

                touching.holds_at = None;
                Some(Finger::Moved {
                    x,
                    y,
                    down: y - before,
                })
            }

            Touched::Up { id } => {
                let touching = self.touching.take_if(|finger| finger.id == id)?;
                let (x, y) = touching.last;

                Some(if touching.has_moved {
                    Finger::Lifted
                } else {
                    Finger::Tapped {
                        x,
                        y,
                        at: touching.at,
                    }
                })
            }

            Touched::Cancelled => self.touching.take().map(|_| Finger::Cancelled),
            Touched::Down { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use vde_wayland::Touched;

    use super::{Finger, HELD_AFTER, Touch};

    const DOWN: Touched = Touched::Down {
        id: 1,
        x: 10.0,
        y: 10.0,
        at: 5,
    };

    #[test]
    fn a_finger_that_barely_moves_taps_and_one_that_moves_scrolls() {
        let mut touch = Touch::default();
        let now = Instant::now();
        let moved = |y| Touched::Moved { id: 1, x: 10.0, y };

        touch.felt(DOWN, now);

        assert_eq!(touch.felt(moved(12.0), now), None);
        assert_eq!(
            touch.felt(Touched::Up { id: 1 }, now),
            Some(Finger::Tapped {
                x: 10.0,
                y: 10.0,
                at: 5
            })
        );

        touch.felt(DOWN, now);

        assert_eq!(
            touch.felt(moved(30.0), now),
            Some(Finger::Moved {
                x: 10.0,
                y: 30.0,
                down: 20.0
            })
        );
        assert_eq!(touch.felt(Touched::Up { id: 1 }, now), Some(Finger::Lifted));
    }

    #[test]
    fn a_finger_that_rests_asks_for_the_menu_and_then_does_not_tap() {
        let mut touch = Touch::default();
        let now = Instant::now();

        touch.felt(DOWN, now);

        assert_eq!(touch.rested(now + Duration::from_millis(100)), None);
        assert_eq!(
            touch.rested(now + HELD_AFTER),
            Some(Finger::Held { x: 10.0, y: 10.0 })
        );
        assert_eq!(touch.felt(Touched::Up { id: 1 }, now), Some(Finger::Lifted));
    }
}
