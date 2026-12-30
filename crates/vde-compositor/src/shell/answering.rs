use std::{collections::HashMap, time::Duration};

use rustix::process::{Pid, Signal, kill_process};
use vde_wm::WindowId;
use wayland_protocols::xdg::shell::server::xdg_wm_base::XdgWmBase;
use wayland_server::{
    Client, Resource,
    backend::{ClientId, DisconnectReason},
};

use super::{Shell, surface::SurfaceId};

const PATIENCE: Duration = Duration::from_secs(6);

#[derive(Debug)]
struct Pulse {
    base: XdgWmBase,
    felt: Option<Duration>,
    awaited: Option<u32>,
    is_hung: bool,
}

#[derive(Debug, Default)]
pub struct Pulses {
    of: HashMap<ClientId, Pulse>,
}

impl Pulse {
    fn gives_up_at(&self) -> Option<Duration> {
        self.awaited
            .and(self.felt)
            .filter(|_| !self.is_hung)
            .map(|felt| felt + PATIENCE)
    }
}

impl Pulses {
    pub fn meet(&mut self, client: &Client, base: &XdgWmBase) {
        self.of.entry(client.id()).or_insert_with(|| Pulse {
            base: base.clone(),
            felt: None,
            awaited: None,
            is_hung: false,
        });
    }

    pub fn part_with(&mut self, client: &ClientId, base: &XdgWmBase) {
        if self.of.get(client).is_some_and(|pulse| pulse.base == *base) {
            self.of.remove(client);
        }
    }

    pub fn is_hung(&self, client: &ClientId) -> bool {
        self.of.get(client).is_some_and(|pulse| pulse.is_hung)
    }

    pub fn gives_up_at(&self) -> Option<Duration> {
        self.of.values().filter_map(Pulse::gives_up_at).min()
    }
}

impl Shell {
    pub(super) fn feel_the_pulse_of(&mut self, surface: SurfaceId) {
        const BETWEEN_TWO: Duration = Duration::from_secs(1);

        let Some(client) = self
            .surfaces
            .get(&surface)
            .and_then(|surface| surface.raw.client())
        else {
            return;
        };
        let (serial, now) = (self.next_serial(), self.now);
        let Some(pulse) = self.pulses.of.get_mut(&client.id()) else {
            return;
        };

        let is_fresh = pulse.felt.is_some_and(|felt| now < felt + BETWEEN_TWO);

        if pulse.awaited.is_none() && !is_fresh {
            pulse.felt = Some(now);
            pulse.awaited = Some(serial);
            pulse.base.ping(serial);
        }
    }

    pub(super) fn asks_for_a_sign_of_life(&mut self, surface: SurfaceId) -> Option<u32> {
        let client = self.surfaces.get(&surface)?.raw.client()?;
        let serial = self.next_serial();

        self.pulses.of.get(&client.id())?.base.ping(serial);
        Some(serial)
    }

    pub(super) fn has_answered(&mut self, client: &Client, serial: u32) {
        self.paste_once_it_is_awake(serial);

        let Some(pulse) = self
            .pulses
            .of
            .get_mut(&client.id())
            .filter(|pulse| pulse.awaited == Some(serial))
        else {
            return;
        };

        pulse.awaited = None;

        if std::mem::take(&mut pulse.is_hung) {
            self.tell_the_watchers();
        }
    }

    pub(super) fn give_up_on_the_silent(&mut self) {
        let mut is_news = false;

        for pulse in self.pulses.of.values_mut() {
            if pulse.gives_up_at().is_some_and(|until| until <= self.now) {
                pulse.is_hung = true;
                is_news = true;
            }
        }

        if is_news {
            self.tell_the_watchers();
        }
    }

    pub(super) fn end(&self, window: WindowId) {
        let Some(surface) = self.toplevels.get(&window).map(|toplevel| toplevel.surface) else {
            return;
        };
        let Some(client) = self
            .surfaces
            .get(&surface)
            .and_then(|surface| surface.raw.client())
        else {
            return;
        };
        let process = self
            .process_of(surface)
            .and_then(Pid::from_raw)
            .filter(|process| *process != rustix::process::getpid());

        if process.is_none_or(|process| kill_process(process, Signal::KILL).is_err()) {
            self.handle
                .backend_handle()
                .kill_client(client.id(), DisconnectReason::ConnectionClosed);
        }
    }
}
