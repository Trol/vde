use crate::touchpad::MOST_FINGERS;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch {
    Lands { finger: i32, across: f64, down: f64 },
    Moves { finger: i32, across: f64, down: f64 },
    Lifts { finger: i32 },
    AllTold,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Finger {
    is_down: bool,
    was_down: bool,
    is_another: bool,
    at: (f64, f64),
    before: (f64, f64),
}

#[derive(Clone, Debug)]
pub struct Touchscreen {
    least: (f64, f64),
    size: (f64, f64),
    fingers: [Finger; MOST_FINGERS],
    slot: usize,
}

impl Touchscreen {
    pub fn of(least: (f64, f64), size: (f64, f64)) -> Self {
        Self {
            least,
            size,
            fingers: [Finger::default(); MOST_FINGERS],
            slot: 0,
        }
    }

    pub const fn turns_to(&mut self, slot: usize) {
        self.slot = slot;
    }

    pub fn touches(&mut self, is_down: bool) {
        if let Some(finger) = self.fingers.get_mut(self.slot) {
            finger.is_another = is_down;
            finger.is_down = is_down;
        }
    }

    pub fn is_across(&mut self, x: i32) {
        if let Some(finger) = self.fingers.get_mut(self.slot) {
            finger.at.0 = ((f64::from(x) - self.least.0) / self.size.0).clamp(0.0, 1.0);
        }
    }

    pub fn is_down(&mut self, y: i32) {
        if let Some(finger) = self.fingers.get_mut(self.slot) {
            finger.at.1 = ((f64::from(y) - self.least.1) / self.size.1).clamp(0.0, 1.0);
        }
    }

    pub fn finish(&mut self) -> Vec<Touch> {
        let mut told = Vec::new();

        for (slot, finger) in (0..).zip(&mut self.fingers) {
            let is_new = finger.is_down && (!finger.was_down || finger.is_another);
            let (across, down) = finger.at;

            if finger.was_down && (!finger.is_down || is_new) {
                told.push(Touch::Lifts { finger: slot });
            }

            if is_new {
                told.push(Touch::Lands {
                    finger: slot,
                    across,
                    down,
                });
            } else if finger.is_down && finger.at != finger.before {
                told.push(Touch::Moves {
                    finger: slot,
                    across,
                    down,
                });
            }

            finger.was_down = finger.is_down;
            finger.is_another = false;
            finger.before = finger.at;
        }

        if !told.is_empty() {
            told.push(Touch::AllTold);
        }

        told
    }
}

#[cfg(test)]
mod tests {
    use super::{Touch, Touchscreen};

    fn put(screen: &mut Touchscreen, slot: usize, (x, y): (i32, i32)) {
        screen.turns_to(slot);
        screen.is_across(x);
        screen.is_down(y);
    }

    #[test]
    fn fingers_land_move_and_lift_each_for_itself() {
        let mut screen = Touchscreen::of((0.0, 0.0), (100.0, 200.0));

        screen.touches(true);
        put(&mut screen, 0, (50, 50));

        assert_eq!(
            screen.finish(),
            [
                Touch::Lands {
                    finger: 0,
                    across: 0.5,
                    down: 0.25
                },
                Touch::AllTold
            ]
        );
        assert_eq!(screen.finish(), []);

        put(&mut screen, 1, (0, 300));
        screen.touches(true);
        put(&mut screen, 0, (25, 50));

        assert_eq!(
            screen.finish(),
            [
                Touch::Moves {
                    finger: 0,
                    across: 0.25,
                    down: 0.25
                },
                Touch::Lands {
                    finger: 1,
                    across: 0.0,
                    down: 1.0
                },
                Touch::AllTold
            ]
        );

        screen.touches(false);

        assert_eq!(
            screen.finish(),
            [Touch::Lifts { finger: 0 }, Touch::AllTold]
        );
    }

    #[test]
    fn a_finger_that_follows_another_at_once_is_a_new_one() {
        let mut screen = Touchscreen::of((0.0, 0.0), (100.0, 100.0));

        screen.touches(true);
        screen.finish();
        screen.touches(true);
        put(&mut screen, 0, (10, 10));

        assert_eq!(
            screen.finish(),
            [
                Touch::Lifts { finger: 0 },
                Touch::Lands {
                    finger: 0,
                    across: 0.1,
                    down: 0.1
                },
                Touch::AllTold
            ]
        );
    }
}
