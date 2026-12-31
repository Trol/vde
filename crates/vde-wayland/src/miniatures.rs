use vde_core::Rect;
use vde_protocol::client::{vde_miniatures_v1::VdeMiniaturesV1, vde_shell_v1::VdeShellV1};
use wayland_client::{QueueHandle, delegate_noop, protocol::wl_surface::WlSurface};

use crate::state::State;

#[derive(Debug)]
pub(crate) struct Miniatures {
    shell: Option<VdeShellV1>,
    made: Option<VdeMiniaturesV1>,
    said: Vec<(String, Rect)>,
}

impl Miniatures {
    pub fn of(shell: Option<VdeShellV1>) -> Self {
        Self {
            shell,
            made: None,
            said: Vec::new(),
        }
    }

    pub const fn are_offered(&self) -> bool {
        self.shell.is_some()
    }

    pub fn show(
        &mut self,
        windows: &[(String, Rect)],
        surface: &WlSurface,
        handle: &QueueHandle<State>,
    ) {
        let Some(shell) = &self.shell else {
            return;
        };
        let is_new = self.made.is_none();
        let made = self
            .made
            .get_or_insert_with(|| shell.get_miniatures(surface, handle, ()));

        if !is_new && self.said == windows {
            return;
        }

        made.clear();

        for (window, Rect { origin, size }) in windows {
            made.show(window.clone(), origin.x, origin.y, size.width, size.height);
        }

        self.said = windows.to_vec();
    }
}

impl Drop for Miniatures {
    fn drop(&mut self) {
        if let Some(made) = self.made.take() {
            made.destroy();
        }
    }
}

delegate_noop!(State: VdeMiniaturesV1);
