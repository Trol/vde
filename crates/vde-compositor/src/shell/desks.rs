use vde_wm::WindowId;
use wayland_protocols::ext::workspace::v1::server::{
    ext_workspace_group_handle_v1::{self, ExtWorkspaceGroupHandleV1, GroupCapabilities},
    ext_workspace_handle_v1::{self, ExtWorkspaceHandleV1, State, WorkspaceCapabilities},
    ext_workspace_manager_v1::{self, ExtWorkspaceManagerV1},
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, backend::ClientId,
    protocol::wl_output::WlOutput,
};

use super::{
    Shell,
    offering::{Audience, Withdrawn},
    seat::Grab,
};
use crate::words;

#[derive(Debug)]
struct Told {
    raw: ExtWorkspaceHandleV1,
    state: State,
    name: String,
}

#[derive(Debug)]
pub struct Pager {
    raw: ExtWorkspaceManagerV1,
    group: ExtWorkspaceGroupHandleV1,
    outputs: Vec<WlOutput>,
    told: Vec<Told>,
    wanted: Option<u32>,
}

impl Pager {
    fn hears(&mut self, states: &[State], outputs: Vec<WlOutput>, handle: &DisplayHandle) {
        let mut is_news = false;

        for gone in self.told.drain(states.len().min(self.told.len())..) {
            self.group.workspace_leave(&gone.raw);
            gone.raw.removed();
            is_news = true;
        }

        for (desk, (told, state)) in (0..).zip(self.told.iter_mut().zip(states)) {
            if told.state != *state {
                told.raw.state(*state);
                told.state = *state;
                is_news = true;
            }

            let name = name_of_the_desk(desk);

            if told.name != name {
                told.raw.name(name.clone());
                told.name = name;
                is_news = true;
            }
        }

        for (desk, state) in (0..).zip(states).skip(self.told.len()) {
            let name = name_of_the_desk(desk);

            if let Some(raw) = self.announced(desk, &name, *state, handle) {
                self.told.push(Told {
                    raw,
                    state: *state,
                    name,
                });
                is_news = true;
            }
        }

        for gone in self.outputs.iter().filter(|known| !outputs.contains(known)) {
            if gone.is_alive() {
                self.group.output_leave(gone);
                is_news = true;
            }
        }

        for come in outputs.iter().filter(|come| !self.outputs.contains(come)) {
            self.group.output_enter(come);
            is_news = true;
        }

        self.outputs = outputs;

        if is_news {
            self.raw.done();
        }
    }

    fn announced(
        &self,
        desk: u32,
        name: &str,
        state: State,
        handle: &DisplayHandle,
    ) -> Option<ExtWorkspaceHandleV1> {
        let raw = self
            .raw
            .client()?
            .create_resource::<ExtWorkspaceHandleV1, _, Shell>(handle, self.raw.version(), desk)
            .ok()?;

        self.raw.workspace(&raw);
        raw.name(name.to_owned());
        raw.coordinates(desk.to_ne_bytes().to_vec());
        raw.capabilities(WorkspaceCapabilities::Activate);
        raw.state(state);
        self.group.workspace_enter(&raw);
        Some(raw)
    }
}

fn name_of_the_desk(desk: u32) -> String {
    words::desktop_numbered(desk + 1)
}

impl Shell {
    pub fn speaks_anew(&mut self) {
        self.tell_windows();
    }

    pub fn has_desks(&mut self, count: u32) {
        if self.desktop.desks() != count {
            self.desktop.has_desks(count);
            self.is_stale = true;
            self.tell_windows();
        }
    }

    pub fn go_to_the_desk(&mut self, desk: u32) {
        self.stop_switching(false);
        self.close_the_overlay();

        if let Some(Grab::Moves { window, .. }) = self.grabs() {
            self.desktop.send(window, Some(desk));
        }

        if self.desktop.go_to(desk) {
            self.dismiss_menus();
            self.is_stale = true;
            self.tell_windows();
            self.look_below_the_pointer(0);
        }
    }

    pub fn go_straight_to(&mut self, place: usize, takes_the_window: bool) {
        let Some(desk) = u32::try_from(place)
            .ok()
            .filter(|desk| *desk < self.desktop.desks())
        else {
            return;
        };

        self.go_with(desk, takes_the_window);
    }

    pub fn step_the_desk(&mut self, is_backwards: bool, takes_the_window: bool) {
        let Some(desk) = self.desktop.desk_beside(is_backwards) else {
            return;
        };

        self.go_with(desk, takes_the_window);
    }

    fn go_with(&mut self, desk: u32, takes_the_window: bool) {
        if takes_the_window && let Some(window) = self.desktop.focused().map(|window| window.id) {
            self.desktop.send(window, Some(desk));
        }

        self.go_to_the_desk(desk);
    }

    pub(super) fn send_to_the_desk(&mut self, window: WindowId, desk: Option<u32>) {
        self.desktop.send(window, desk);
        self.is_stale = true;
        self.tell_windows();
        self.look_below_the_pointer(0);
    }

    pub(super) fn take_back_the_desktops(&mut self) {
        let pagers = std::mem::take(&mut self.pagers);
        let (kept, refused): (Vec<Pager>, Vec<Pager>) = pagers
            .into_iter()
            .partition(|pager| self.still_lets::<ExtWorkspaceManagerV1>(&pager.raw));

        self.pagers = kept;

        for mut pager in refused {
            pager.hears(&[], Vec::new(), &self.handle);
            pager.group.removed();
            pager.raw.done();
            self.offering
                .withdraw(self.now, Withdrawn::Pager(pager.raw));
        }
    }

    pub(super) fn desks_asking(&self) -> impl Iterator<Item = u32> {
        self.toplevels
            .iter()
            .filter(|(_, toplevel)| toplevel.asks_to_be_seen)
            .filter_map(|(window, _)| self.desktop.desk_of(*window))
    }

    pub(super) fn tell_the_pagers(&mut self) {
        let asking: Vec<u32> = self.desks_asking().collect();
        let states: Vec<State> = (0..self.desktop.desks())
            .map(|desk| {
                let mut state = State::empty();

                state.set(State::Active, desk == self.desktop.shown());
                state.set(State::Urgent, asking.contains(&desk));
                state
            })
            .collect();

        for pager in &mut self.pagers {
            let outputs = self
                .screens
                .iter()
                .flat_map(|screen| &screen.bound)
                .filter(|output| output.id().same_client_as(&pager.raw.id()))
                .cloned()
                .collect();

            pager.hears(&states, outputs, &self.handle);
        }
    }
}

impl GlobalDispatch<ExtWorkspaceManagerV1, Audience> for Shell {
    fn bind(
        shell: &mut Self,
        handle: &DisplayHandle,
        client: &Client,
        new: New<ExtWorkspaceManagerV1>,
        _: &Audience,
        data: &mut DataInit<'_, Self>,
    ) {
        let raw = data.init(new, ());

        if !shell.lets::<ExtWorkspaceManagerV1>(client) {
            raw.done();
            shell.offering.withdraw(shell.now, Withdrawn::Pager(raw));
            return;
        }

        let Ok(group) =
            client.create_resource::<ExtWorkspaceGroupHandleV1, _, Self>(handle, raw.version(), ())
        else {
            return;
        };

        raw.workspace_group(&group);
        group.capabilities(GroupCapabilities::empty());
        shell.pagers.push(Pager {
            raw,
            group,
            outputs: Vec::new(),
            told: Vec::new(),
            wanted: None,
        });
        shell.tell_the_pagers();
    }

    fn can_view(client: Client, audience: &Audience) -> bool {
        audience.holds(&client)
    }
}

impl Dispatch<ExtWorkspaceManagerV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &ExtWorkspaceManagerV1,
        request: ext_workspace_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        match request {
            ext_workspace_manager_v1::Request::Commit => {
                let wanted = shell
                    .pagers
                    .iter_mut()
                    .find(|pager| pager.raw == *raw)
                    .and_then(|pager| pager.wanted.take());

                if let Some(desk) = wanted.filter(|_| !shell.is_locked()) {
                    shell.go_to_the_desk(desk);
                }
            }

            ext_workspace_manager_v1::Request::Stop => {
                shell.pagers.retain(|pager| pager.raw != *raw);
                shell.offering.keeps_back(raw);
                raw.finished();
            }

            _ => {}
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &ExtWorkspaceManagerV1, (): &()) {
        shell.pagers.retain(|pager| pager.raw != *raw);
        shell.offering.keeps_back(raw);
    }
}

impl Dispatch<ExtWorkspaceGroupHandleV1, ()> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ExtWorkspaceGroupHandleV1,
        _: ext_workspace_group_handle_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<ExtWorkspaceHandleV1, u32> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &ExtWorkspaceHandleV1,
        request: ext_workspace_handle_v1::Request,
        desk: &u32,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let ext_workspace_handle_v1::Request::Activate = request {
            for pager in &mut shell.pagers {
                if pager.told.iter().any(|told| told.raw == *raw) {
                    pager.wanted = Some(*desk);
                }
            }
        }
    }
}
