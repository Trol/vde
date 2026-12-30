use vde_protocol::server::vde_switching_v1::{self, VdeSwitchingV1};
use vde_wm::WindowId;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, backend::ClientId};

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
        self.leave_the_overview();

        let has_a_focus = self.desktop.focused().is_some();
        let begins = self.switching.is_none();
        let switching = self.switching.get_or_insert_with(|| Switching {
            latest_first: self.desktop.latest_first_here(),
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
        let at = switching.at as u32;

        if begins {
            self.tell_what_there_is_to_switch_to();
        }

        for switcher in &self.switchers {
            switcher.chosen(at);
        }

        self.rearrange(arranged);
    }

    fn tell_what_there_is_to_switch_to(&self) {
        let Some(switching) = &self.switching else {
            return;
        };

        for switcher in &self.switchers {
            for (window, _) in &switching.latest_first {
                let (title, app_id) = self
                    .toplevels
                    .get(window)
                    .map(|toplevel| (toplevel.title.clone(), toplevel.app_id.clone()))
                    .unwrap_or_default();

                switcher.window(title, app_id);
            }

            switcher.begins();
        }
    }

    pub fn stop_switching(&mut self, takes_the_window: bool) {
        let Some(switching) = self.switching.take() else {
            return;
        };

        for switcher in &self.switchers {
            switcher.ends();
        }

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

impl Dispatch<VdeSwitchingV1, ()> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &VdeSwitchingV1,
        _: vde_switching_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &VdeSwitchingV1, (): &()) {
        shell.switchers.retain(|switcher| switcher != raw);
    }
}
