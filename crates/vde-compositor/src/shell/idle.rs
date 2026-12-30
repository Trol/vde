use std::{collections::HashMap, time::Duration};

use vde_protocol::server::vde_awake_v1::{self, VdeAwakeV1};
use wayland_protocols::{
    ext::idle_notify::v1::server::{
        ext_idle_notification_v1::{self, ExtIdleNotificationV1},
        ext_idle_notifier_v1::{self, ExtIdleNotifierV1},
    },
    wp::idle_inhibit::zv1::server::{
        zwp_idle_inhibit_manager_v1::{self, ZwpIdleInhibitManagerV1},
        zwp_idle_inhibitor_v1::{self, ZwpIdleInhibitorV1},
    },
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, Resource, backend::ClientId};

use super::{Shell, surface::SurfaceId};

#[derive(Debug)]
struct Notice {
    raw: ExtIdleNotificationV1,
    after: Duration,
    since: Duration,
    heeds_what_is_shown: bool,
    is_idle: bool,
}

#[derive(Debug, Default)]
pub struct Idle {
    pub rests_after: Option<Duration>,
    last_input: Option<Duration>,
    kept_awake: Option<Duration>,
    is_kept_awake: bool,
    notices: Vec<Notice>,
    inhibitors: HashMap<ZwpIdleInhibitorV1, SurfaceId>,
    awake: HashMap<VdeAwakeV1, String>,
    pub kept_lit_by: Option<String>,
}

impl Idle {
    fn since(&self, heeds_what_is_shown: bool) -> Duration {
        let kept_awake = self.kept_awake.filter(|_| heeds_what_is_shown);

        self.last_input.max(kept_awake).unwrap_or_default()
    }

    fn due(&self, notice: &Notice) -> Duration {
        self.since(notice.heeds_what_is_shown).max(notice.since) + notice.after
    }

    fn rests_from(&self, is_locked: bool) -> Option<Duration> {
        const ONCE_LOCKED: Duration = Duration::from_secs(60);

        let after = self.rests_after?;

        Some(
            self.since(true)
                + if is_locked {
                    after.min(ONCE_LOCKED)
                } else {
                    after
                },
        )
    }
}

impl Shell {
    pub fn someone_is_here(&mut self, now: Duration) {
        self.idle.last_input = Some(now);

        for notice in &mut self.idle.notices {
            if std::mem::take(&mut notice.is_idle) {
                notice.raw.resumed();
            }
        }
    }

    pub const fn rests_after(&mut self, after: Option<Duration>) {
        self.idle.rests_after = after;
    }

    pub fn is_at_rest(&self) -> bool {
        !self.idle.is_kept_awake
            && self
                .idle
                .rests_from(self.is_locked())
                .is_some_and(|from| from <= self.now)
    }

    pub(super) fn keep_awake(&mut self, held: VdeAwakeV1, program: String) {
        self.idle.awake.insert(held, program);
    }

    pub(super) fn grow_idle(&mut self) {
        let kept_lit_by = self.what_keeps_the_screens_lit();
        let is_kept_awake = kept_lit_by.is_some();

        self.idle.last_input.get_or_insert(self.now);
        self.idle.is_kept_awake = is_kept_awake;

        if is_kept_awake {
            self.idle.kept_awake = Some(self.now);
        }

        if kept_lit_by != self.idle.kept_lit_by {
            self.idle.kept_lit_by = kept_lit_by;
            self.tell_the_watchers();
        }

        let mut notices = std::mem::take(&mut self.idle.notices);

        for notice in &mut notices {
            let is_due =
                !(notice.heeds_what_is_shown && is_kept_awake) && self.idle.due(notice) <= self.now;

            if is_due && !notice.is_idle {
                notice.is_idle = true;
                notice.raw.idled();
            }
        }

        self.idle.notices = notices;
    }

    fn what_keeps_the_screens_lit(&self) -> Option<String> {
        let seen = self
            .idle
            .inhibitors
            .values()
            .find(|surface| self.is_seen(**surface));

        if let Some(surface) = seen {
            let program = self
                .window_of(*surface)
                .and_then(|window| self.toplevels.get(&window))
                .map(|toplevel| toplevel.app_id.clone());

            return Some(program.unwrap_or_default());
        }

        self.idle
            .awake
            .values()
            .min()
            .filter(|_| !self.is_locked())
            .cloned()
    }

    pub(super) fn grows_idle_at(&self) -> Option<Duration> {
        let Idle {
            is_kept_awake,
            notices,
            ..
        } = &self.idle;

        notices
            .iter()
            .filter(|notice| !notice.is_idle && !(notice.heeds_what_is_shown && *is_kept_awake))
            .map(|notice| self.idle.due(notice))
            .chain(
                self.idle
                    .rests_from(self.is_locked())
                    .filter(|from| !is_kept_awake && *from > self.now),
            )
            .min()
    }

    fn is_seen(&self, surface: SurfaceId) -> bool {
        !self.is_put_away(surface)
            && self
                .surfaces
                .get(&surface)
                .is_some_and(|surface| !surface.on.is_empty())
    }
}

impl Dispatch<ExtIdleNotifierV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        _: &ExtIdleNotifierV1,
        request: ext_idle_notifier_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let (id, timeout, heeds_what_is_shown) = match request {
            ext_idle_notifier_v1::Request::GetIdleNotification { id, timeout, .. } => {
                (id, timeout, true)
            }

            ext_idle_notifier_v1::Request::GetInputIdleNotification { id, timeout, .. } => {
                (id, timeout, false)
            }

            _ => return,
        };

        let notice = Notice {
            raw: data.init(id, ()),
            after: Duration::from_millis(timeout.into()),
            since: shell.now,
            heeds_what_is_shown,
            is_idle: false,
        };

        shell.idle.notices.push(notice);
    }
}

impl Dispatch<ExtIdleNotificationV1, ()> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ExtIdleNotificationV1,
        _: ext_idle_notification_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &ExtIdleNotificationV1, (): &()) {
        shell.idle.notices.retain(|notice| notice.raw != *raw);
    }
}

impl Dispatch<ZwpIdleInhibitManagerV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        _: &ZwpIdleInhibitManagerV1,
        request: zwp_idle_inhibit_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let zwp_idle_inhibit_manager_v1::Request::CreateInhibitor { id, surface } = request {
            let inhibitor = data.init(id, ());

            if let Some(&surface) = surface.data::<SurfaceId>() {
                shell.idle.inhibitors.insert(inhibitor, surface);
            }
        }
    }
}

impl Dispatch<ZwpIdleInhibitorV1, ()> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ZwpIdleInhibitorV1,
        _: zwp_idle_inhibitor_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &ZwpIdleInhibitorV1, (): &()) {
        shell.idle.inhibitors.remove(raw);
    }
}

impl Dispatch<VdeAwakeV1, ()> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &VdeAwakeV1,
        _: vde_awake_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &VdeAwakeV1, (): &()) {
        shell.idle.awake.remove(raw);
    }
}
