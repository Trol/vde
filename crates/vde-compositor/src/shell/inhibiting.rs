use wayland_protocols::wp::keyboard_shortcuts_inhibit::zv1::server::{
    zwp_keyboard_shortcuts_inhibit_manager_v1::{self, ZwpKeyboardShortcutsInhibitManagerV1},
    zwp_keyboard_shortcuts_inhibitor_v1::{self, ZwpKeyboardShortcutsInhibitorV1},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, Resource, backend::ClientId};

use super::{Shell, surface::SurfaceId};

#[derive(Debug)]
pub struct Inhibitor {
    raw: ZwpKeyboardShortcutsInhibitorV1,
    surface: SurfaceId,
    is_active: bool,
}

impl Shell {
    pub fn takes_all_keys(&self) -> bool {
        self.inhibitors
            .iter()
            .any(|inhibitor| inhibitor.is_active && Some(inhibitor.surface) == self.typed_into())
    }

    pub fn learns_a_key(&self) -> bool {
        const SETTINGS: &str = "vde-settings";

        self.takes_all_keys()
            && self
                .desktop
                .focused()
                .and_then(|window| self.toplevels.get(&window.id))
                .is_some_and(|toplevel| toplevel.app_id == SETTINGS)
    }

    pub fn hear_the_shortcuts_again(&mut self) {
        let typed_into = self.typed_into();

        for inhibitor in &mut self.inhibitors {
            if inhibitor.is_active && Some(inhibitor.surface) == typed_into {
                inhibitor.is_active = false;
                inhibitor.raw.inactive();
            }
        }
    }

    pub(super) fn gives_all_keys_to(&mut self, surface: SurfaceId) {
        for inhibitor in &mut self.inhibitors {
            if inhibitor.surface == surface && !inhibitor.is_active {
                inhibitor.is_active = true;
                inhibitor.raw.active();
            }
        }
    }
}

impl Dispatch<ZwpKeyboardShortcutsInhibitManagerV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &ZwpKeyboardShortcutsInhibitManagerV1,
        request: zwp_keyboard_shortcuts_inhibit_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let zwp_keyboard_shortcuts_inhibit_manager_v1::Request::InhibitShortcuts {
            id,
            surface,
            ..
        } = request
        else {
            return;
        };
        let made = data.init(id, ());
        let Some(&surface) = surface.data::<SurfaceId>() else {
            return;
        };

        if shell
            .inhibitors
            .iter()
            .any(|inhibitor| inhibitor.surface == surface)
        {
            raw.post_error(
                zwp_keyboard_shortcuts_inhibit_manager_v1::Error::AlreadyInhibited,
                "the surface is given all keys already",
            );
            return;
        }

        shell.inhibitors.push(Inhibitor {
            raw: made,
            surface,
            is_active: false,
        });
        shell.gives_all_keys_to(surface);
    }
}

impl Dispatch<ZwpKeyboardShortcutsInhibitorV1, ()> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ZwpKeyboardShortcutsInhibitorV1,
        _: zwp_keyboard_shortcuts_inhibitor_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &ZwpKeyboardShortcutsInhibitorV1, (): &()) {
        shell.inhibitors.retain(|inhibitor| inhibitor.raw != *raw);
    }
}
