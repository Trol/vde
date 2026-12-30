use std::time::Duration;

use vde_input::Input;
use vde_protocol::server::vde_launcher_v1::VdeLauncherV1;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, Resource, backend::ClientId};

use super::Shell;

#[derive(Debug)]
pub struct Launcher {
    raw: VdeLauncherV1,
    is_on_its_way: bool,
    typed_ahead: Vec<(Input, Duration)>,
}

impl Shell {
    pub fn open_the_launcher(&mut self) {
        if self.close_the_overlay() {
            return;
        }

        if let Some(launcher) = &mut self.launcher
            && !launcher.is_on_its_way
        {
            launcher.raw.asked();
            launcher.is_on_its_way = true;
        }
    }

    pub(super) fn let_launch(&mut self, raw: VdeLauncherV1) {
        self.forget_what_was_typed_ahead();
        self.launcher = Some(Launcher {
            raw,
            is_on_its_way: false,
            typed_ahead: Vec::new(),
        });
    }

    pub(super) fn is_typed_ahead(&mut self, input: Input, at: Duration) -> bool {
        const PATIENCE: Duration = Duration::from_secs(3);

        let Some(launcher) = &mut self.launcher else {
            return false;
        };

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
        let Some(launcher) = &mut self.launcher else {
            return Vec::new();
        };

        launcher.is_on_its_way = false;
        std::mem::take(&mut launcher.typed_ahead)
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
        if shell
            .launcher
            .as_ref()
            .is_some_and(|launcher| launcher.raw == *raw)
        {
            shell.forget_what_was_typed_ahead();
            shell.launcher = None;
        }
    }
}
