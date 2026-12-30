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

    pub fn close(&mut self, id: WindowId) -> Option<Window> {
        let at = self.at(id)?;

        Some(self.lowest_first.remove(at))
    }

    pub fn raise(&mut self, id: WindowId) {
        if let Some(window) = self.close(id) {
            self.lowest_first.push(window);
        }
    }

    pub fn window_mut(&mut self, id: WindowId) -> Option<&mut Window> {
        let at = self.at(id)?;

        self.lowest_first.get_mut(at)
    }

    pub fn focused(&self) -> Option<&Window> {
        self.lowest_first.last()
    }

    pub fn lowest_first(&self) -> &[Window] {
        &self.lowest_first
    }

    fn at(&self, id: WindowId) -> Option<usize> {
        self.lowest_first.iter().position(|window| window.id == id)
    }
}

#[cfg(test)]
mod tests {
    use vde_core::Rect;

    use super::Desktop;
    use crate::window::{Placement, Window, WindowId};

    fn with_windows(ids: impl IntoIterator<Item = u64>) -> Desktop {
        let mut desktop = Desktop::default();

        for id in ids {
            desktop.open(Window {
                id: WindowId(id),
                floating: Rect::new(0, 0, 10, 10),
                placement: Placement::Floating,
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
    fn a_window_that_is_gone_changes_nothing() {
        let mut desktop = with_windows([1, 2]);

        let before = desktop.clone();

        desktop.raise(WindowId(9));

        assert_eq!(desktop.close(WindowId(9)), None);
        assert_eq!(desktop, before);
    }
}
