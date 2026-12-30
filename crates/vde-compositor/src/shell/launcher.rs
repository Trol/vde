use std::time::Duration;

use vde_input::Input;
use vde_protocol::server::{vde_launcher_v1::VdeLauncherV1, vde_shell_v1::Way};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, Resource, backend::ClientId};

use super::Shell;

#[derive(Debug)]
struct Launcher {
    raw: VdeLauncherV1,
    way: Way,
}

#[derive(Debug)]
pub struct Launchers {
    pub prefers: Way,
    all: Vec<Launcher>,
    is_on_its_way: bool,
    typed_ahead: Vec<(Input, Duration)>,
}

impl Default for Launchers {
    fn default() -> Self {
        Self {
            prefers: Way::Search,
            all: Vec::new(),
            is_on_its_way: false,
            typed_ahead: Vec::new(),
        }
    }
}

impl Shell {
    pub fn choose_programs_by(&mut self, way: Way) {
        self.launchers.prefers = way;
    }

    pub fn open_the_launcher(&mut self) {
        self.open_a_launcher(self.launchers.prefers);
    }

    pub fn search(&mut self) {
        self.open_a_launcher(Way::Search);
    }

    pub fn show_what_was_copied(&mut self) {
        self.open_a_launcher(Way::Copied);
    }

    pub(super) fn open_a_launcher(&mut self, way: Way) {
        self.leave_the_overview();

        if self.close_the_overlay() || self.close_the_menus_of_parts() {
            return;
        }

        let screen = self
            .screen_in_use()
            .map_or_else(String::new, |screen| screen.shown.name.clone());
        let Launchers {
            all, is_on_its_way, ..
        } = &mut self.launchers;
        let asked = all.iter().find(|launcher| launcher.way == way).or_else(|| {
            all.iter()
                .find(|launcher| way != Way::Copied && launcher.way != Way::Copied)
        });

        if let Some(launcher) = asked.filter(|_| !*is_on_its_way) {
            launcher.raw.asked(screen);
            *is_on_its_way = true;
        }
    }

    pub(super) fn let_launch(&mut self, raw: VdeLauncherV1, way: Way) {
        self.forget_what_was_typed_ahead();
        self.launchers.all.retain(|launcher| launcher.way != way);
        self.launchers.all.push(Launcher { raw, way });
    }

    pub(super) fn is_typed_ahead(&mut self, input: Input, at: Duration) -> bool {
        const PATIENCE: Duration = Duration::from_secs(3);

        let launcher = &mut self.launchers;

        if !launcher.is_on_its_way || !matches!(input, Input::Key { .. }) {
            return false;
        }

        let is_lost = launcher
            .typed_ahead
            .first()
            .is_some_and(|(_, first)| at.saturating_sub(*first) > PATIENCE);

        if is_lost {
            self.forget_what_was_typed_ahead();
            return false;
        }

        launcher.typed_ahead.push((input, at));
        true
    }

    pub(super) fn type_what_was_typed_ahead(&mut self) {
        for (input, at) in self.taken_from_the_launcher() {
            self.hear(input, at);
        }
    }

    pub(super) fn forget_what_was_typed_ahead(&mut self) {
        for (input, at) in self.taken_from_the_launcher() {
            if let Input::Key {
                code,
                is_pressed: false,
            } = input
                && self.holds_the_key(code)
            {
                self.hear(input, at);
            }
        }
    }

    fn taken_from_the_launcher(&mut self) -> Vec<(Input, Duration)> {
        self.launchers.is_on_its_way = false;
        std::mem::take(&mut self.launchers.typed_ahead)
    }
}

impl Dispatch<VdeLauncherV1, ()> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &VdeLauncherV1,
        _: <VdeLauncherV1 as Resource>::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &VdeLauncherV1, (): &()) {
        let launchers = &mut shell.launchers.all;
        let before = launchers.len();

        launchers.retain(|launcher| launcher.raw != *raw);

        if launchers.len() != before {
            shell.forget_what_was_typed_ahead();
        }
    }
}
