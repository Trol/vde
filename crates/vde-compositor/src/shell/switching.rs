use vde_wm::WindowId;

use super::Shell;

#[derive(Debug)]
pub struct Switching {
    latest_first: Vec<(WindowId, bool)>,
    at: usize,
}

impl Switching {
    fn arranged(&self, chosen: Option<usize>) -> Vec<(WindowId, bool)> {
        let chosen = chosen.map(|at| (self.latest_first[at].0, false));

        self.latest_first
            .iter()
            .rev()
            .copied()
            .filter(|(window, _)| chosen.is_none_or(|(chosen, _)| chosen != *window))
            .chain(chosen)
            .collect()
    }
}

impl Shell {
    pub fn switch_windows(&mut self, is_backwards: bool) {
        self.close_the_overlay();

        let has_a_focus = self.desktop.focused().is_some();
        let switching = self.switching.get_or_insert_with(|| Switching {
            latest_first: self.desktop.latest_first(),
            at: 0,
        });
        let count = switching.latest_first.len();

        if count == 0 {
            self.switching = None;
            return;
        }

        if has_a_focus {
            switching.at = if is_backwards {
                switching.at + count - 1
            } else {
                switching.at + 1
            } % count;
        }

        let arranged = switching.arranged(Some(switching.at));

        self.rearrange(arranged);
    }

    pub fn stop_switching(&mut self, takes_the_window: bool) {
        let Some(switching) = self.switching.take() else {
            return;
        };

        if takes_the_window {
            self.focus();
        } else {
            self.rearrange(switching.arranged(None));
        }
    }

    pub fn close_the_focused(&mut self) {
        if let Some(window) = self.desktop.focused().map(|window| window.id) {
            self.ask_to_close(window);
        }
    }

    pub(super) fn ask_to_close(&mut self, window: WindowId) {
        if let Some(toplevel) = self.toplevels.get(&window) {
            let surface = toplevel.surface;

            toplevel.ask_to_close();
            self.feel_the_pulse_of(surface);
        }
    }

    fn rearrange(&mut self, lowest_first: Vec<(WindowId, bool)>) {
        self.desktop.arrange(lowest_first);
        self.is_stale = true;
        self.tell_windows();
    }
}
