use std::process;

use vde_wm::WindowId;
use wayland_protocols::ext::foreign_toplevel_list::v1::server::{
    ext_foreign_toplevel_handle_v1::{self, ExtForeignToplevelHandleV1},
    ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, backend::ClientId,
};

use super::{Shell, sandbox::Guest};

#[derive(Debug)]
struct Known {
    window: WindowId,
    title: String,
    app_id: String,
    raw: ExtForeignToplevelHandleV1,
}

#[derive(Debug)]
pub struct Listener {
    raw: ExtForeignToplevelListV1,
    known: Vec<Known>,
}

impl Listener {
    fn hears(&mut self, open: &[(WindowId, String, String)], handle: &DisplayHandle) {
        for gone in self
            .known
            .extract_if(.., |known| !open.iter().any(|(id, ..)| *id == known.window))
        {
            gone.raw.closed();
        }

        for (window, title, app_id) in open {
            if let Some(known) = self.known.iter_mut().find(|known| known.window == *window) {
                let is_same = known.title == *title && known.app_id == *app_id;

                if !is_same {
                    known.title.clone_from(title);
                    known.app_id.clone_from(app_id);
                    known.tell();
                }
            } else if let Some(raw) = self.announced(*window, handle) {
                let known = Known {
                    window: *window,
                    title: title.clone(),
                    app_id: app_id.clone(),
                    raw,
                };

                known.raw.identifier(identifier_of(*window));
                known.tell();
                self.known.push(known);
            }
        }
    }

    fn announced(
        &self,
        window: WindowId,
        handle: &DisplayHandle,
    ) -> Option<ExtForeignToplevelHandleV1> {
        let made = self
            .raw
            .client()?
            .create_resource::<ExtForeignToplevelHandleV1, _, Shell>(
                handle,
                self.raw.version(),
                window,
            )
            .ok()?;

        self.raw.toplevel(&made);
        Some(made)
    }
}

impl Known {
    fn tell(&self) {
        self.raw.title(self.title.clone());
        self.raw.app_id(self.app_id.clone());
        self.raw.done();
    }
}

impl Shell {
    pub(super) fn tell_the_listeners(&mut self) {
        if self.listeners.is_empty() {
            return;
        }

        let mut open: Vec<(WindowId, String, String)> = self
            .toplevels
            .iter()
            .filter(|(id, _)| self.desktop.window(**id).is_some())
            .map(|(id, toplevel)| (*id, toplevel.title.clone(), toplevel.app_id.clone()))
            .collect();

        open.sort_by_key(|(window, ..)| window.0);

        for listener in &mut self.listeners {
            listener.hears(&open, &self.handle);
        }
    }
}

impl GlobalDispatch<ExtForeignToplevelListV1, ()> for Shell {
    fn bind(
        shell: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<ExtForeignToplevelListV1>,
        (): &(),
        data: &mut DataInit<'_, Self>,
    ) {
        let raw = data.init(new, ());

        shell.listeners.push(Listener {
            raw,
            known: Vec::new(),
        });
        shell.tell_the_listeners();
    }

    fn can_view(client: Client, (): &()) -> bool {
        Guest::is_trusted(&client)
    }
}

impl Dispatch<ExtForeignToplevelListV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &ExtForeignToplevelListV1,
        request: ext_foreign_toplevel_list_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, ext_foreign_toplevel_list_v1::Request::Stop) {
            shell.listeners.retain(|listener| listener.raw != *raw);
            raw.finished();
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &ExtForeignToplevelListV1, (): &()) {
        shell.listeners.retain(|listener| listener.raw != *raw);
    }
}

impl Dispatch<ExtForeignToplevelHandleV1, WindowId> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ExtForeignToplevelHandleV1,
        _: ext_foreign_toplevel_handle_v1::Request,
        _: &WindowId,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

pub(super) fn identifier_of(window: WindowId) -> String {
    format!("vde-{}-{}", process::id(), window.0)
}
