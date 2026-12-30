use vde_core::{Point, Rect, Size};

use crate::window::{Window, WindowId};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Desktop {
    lowest_first: Vec<Window>,
}

impl Desktop {
    pub fn open(&mut self, window: Window) {
        self.close(window.id);
        self.lowest_first.push(window);
    }

    pub fn place_for(&self, size: Size, free: Rect) -> Rect {
        const STEP: i32 = 32;

        let middle = |start: i32, whole: i32, length: i32| start + (whole - length).max(0) / 2;
        let mut origin = Point {
            x: middle(free.origin.x, free.size.width, size.width),
            y: middle(free.origin.y, free.size.height, size.height),
        };

        for _ in &self.lowest_first {
            let is_taken = self
                .lowest_first
                .iter()
                .any(|window| window.floating.origin == origin);

            if !is_taken {
                break;
            }

            origin.x += STEP;
            origin.y += STEP;
        }

        if !free.holds(origin) {
            origin = free.origin;
        }

        Rect { origin, size }
    }

    pub fn close(&mut self, id: WindowId) -> Option<Window> {
        let at = self.at(id)?;

        Some(self.lowest_first.remove(at))
    }

    pub fn raise(&mut self, id: WindowId) {
        if let Some(window) = self.close(id) {
            self.lowest_first.push(Window {
                is_minimized: false,
                ..window
            });
        }
    }

    pub fn arrange(&mut self, lowest_first: impl IntoIterator<Item = (WindowId, bool)>) {
        for (id, is_minimized) in lowest_first {
            if let Some(window) = self.close(id) {
                self.lowest_first.push(Window {
                    is_minimized,
                    ..window
                });
            }
        }
    }

    pub fn latest_first(&self) -> Vec<(WindowId, bool)> {
        let (minimized, shown): (Vec<&Window>, Vec<&Window>) = self
            .lowest_first
            .iter()
            .rev()
            .partition(|window| window.is_minimized);

        shown
            .into_iter()
            .chain(minimized)
            .map(|window| (window.id, window.is_minimized))
            .collect()
    }

    pub fn window_mut(&mut self, id: WindowId) -> Option<&mut Window> {
        let at = self.at(id)?;

        self.lowest_first.get_mut(at)
    }

    pub fn window(&self, id: WindowId) -> Option<&Window> {
        self.lowest_first.get(self.at(id)?)
    }

    pub fn focused(&self) -> Option<&Window> {
        self.lowest_first().next_back()
    }

    pub fn lowest_first(&self) -> impl DoubleEndedIterator<Item = &Window> {
        self.lowest_first
            .iter()
            .filter(|window| !window.is_minimized)
    }

    fn at(&self, id: WindowId) -> Option<usize> {
        self.lowest_first.iter().position(|window| window.id == id)
    }
}

#[cfg(test)]
mod tests {
    use vde_core::{Rect, Size};

    use super::Desktop;
    use crate::window::{Placement, Window, WindowId};

    fn with_windows(ids: impl IntoIterator<Item = u64>) -> Desktop {
        let mut desktop = Desktop::default();

        for id in ids {
            desktop.open(Window {
                id: WindowId(id),
                floating: Rect::new(0, 0, 10, 10),
                placement: Placement::Floating,
                is_minimized: false,
            });
        }

        desktop
    }

    fn focused(desktop: &Desktop) -> Option<WindowId> {
        desktop.focused().map(|window| window.id)
    }

    #[test]
    fn closing_the_focused_window_focuses_the_one_used_before_it() {
        let mut desktop = with_windows([1, 2, 3]);

        desktop.raise(WindowId(1));

        assert_eq!(focused(&desktop), Some(WindowId(1)));

        desktop.close(WindowId(1));

        assert_eq!(focused(&desktop), Some(WindowId(3)));
    }

    #[test]
    fn a_minimized_window_is_seen_and_focused_again_once_it_is_raised() {
        let mut desktop = with_windows([1, 2]);
        let seen = |desktop: &Desktop| -> Vec<u64> {
            desktop.lowest_first().map(|window| window.id.0).collect()
        };

        desktop.window_mut(WindowId(2)).unwrap().is_minimized = true;

        assert_eq!(seen(&desktop), [1]);
        assert_eq!(focused(&desktop), Some(WindowId(1)));

        desktop.raise(WindowId(2));

        assert_eq!(seen(&desktop), [1, 2]);
        assert_eq!(focused(&desktop), Some(WindowId(2)));
    }

    #[test]
    fn a_window_opens_in_the_middle_and_beside_one_that_is_there_already() {
        let free = Rect::new(100, 50, 110, 210);
        let size = Size {
            width: 10,
            height: 10,
        };
        let vast = Size {
            width: 500,
            height: 500,
        };
        let mut desktop = Desktop::default();

        for (id, left) in [(1, 150), (2, 182), (3, 100)] {
            let floating = desktop.place_for(size, free);

            assert_eq!(floating.origin.x, left);
            desktop.open(Window {
                id: WindowId(id),
                floating,
                placement: Placement::Floating,
                is_minimized: false,
            });
        }

        assert_eq!(Desktop::default().place_for(vast, free).origin, free.origin);
    }

    #[test]
    fn a_window_that_is_gone_changes_nothing() {
        let mut desktop = with_windows([1, 2]);

        let before = desktop.clone();

        desktop.raise(WindowId(9));

        assert_eq!(desktop.close(WindowId(9)), None);
        assert_eq!(desktop, before);
    }
}
