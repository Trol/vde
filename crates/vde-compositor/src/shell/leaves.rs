use vde_config::Power;
use vde_protocol::server::vde_captures_v1::{self, VdeCapturesV1};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, backend::ClientId};

use super::{Shell, sandbox::Guest};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    Awaited,
    Given,
    Refused,
}

#[derive(Debug)]
struct Asked {
    number: u32,
    client: ClientId,
    process: u32,
    leave: Leave,
}

#[derive(Debug, Default)]
pub struct Leaves {
    needs_none: bool,
    keeper: Option<VdeCapturesV1>,
    asked: Vec<Asked>,
    last: u32,
}

impl Leaves {
    pub fn tells_of_a_refusal(&self, program: Option<&str>, power: Power) {
        if let Some(keeper) = &self.keeper {
            keeper.refused(
                program.unwrap_or_default().to_owned(),
                power.key().to_owned(),
            );
        }
    }
}

impl Shell {
    pub fn asks_before_a_capture(&mut self, asks: bool) {
        self.leaves.needs_none = !asks;
        self.the_leaves_have_changed();
    }

    pub(super) fn leave_of(&self, client: &Client) -> Option<Leave> {
        let is_ours = matches!(Guest::of(client), Some(Guest::Part | Guest::Helper));

        if is_ours || self.leaves.needs_none {
            return Some(Leave::Given);
        }

        self.leaves
            .asked
            .iter()
            .find(|asked| asked.client == client.id())
            .map(|asked| asked.leave)
    }

    pub(super) fn may_see_the_screens(&self, client: &Client) -> bool {
        self.leave_of(client) == Some(Leave::Given)
    }

    pub(super) fn asks_for_leave(&mut self, client: &Client) -> Leave {
        if let Some(leave) = self.leave_of(client) {
            return leave;
        }

        let process = client
            .get_credentials(&self.handle)
            .ok()
            .and_then(|known| u32::try_from(known.pid).ok())
            .unwrap_or_default();

        self.leaves.last = self.leaves.last.wrapping_add(1);

        let asked = Asked {
            number: self.leaves.last,
            client: client.id(),
            process,
            leave: Leave::Awaited,
        };

        if let Some(keeper) = &self.leaves.keeper {
            keeper.asked(asked.number, process);
        }

        self.leaves.asked.push(asked);
        Leave::Awaited
    }

    pub(super) fn takes_the_leave_of(&mut self, client: &ClientId) {
        let known = self
            .leaves
            .asked
            .iter_mut()
            .find(|asked| asked.client == *client);

        if let Some(asked) = known {
            asked.leave = Leave::Refused;
        }
    }

    pub(super) fn is_answered_for_by(&mut self, keeper: VdeCapturesV1) {
        for asked in &self.leaves.asked {
            keeper.asked(asked.number, asked.process);
        }

        self.leaves.keeper = Some(keeper);

        for (program, power) in self.offering.refused() {
            self.leaves.tells_of_a_refusal(program, power);
        }
    }

    pub(super) fn forget_who_left(&mut self) {
        let clients = self.handle.backend_handle();
        let left = self.leaves.asked.extract_if(.., |asked| {
            clients.get_client_data(asked.client.clone()).is_err()
        });

        for asked in left {
            if let Some(keeper) = &self.leaves.keeper {
                keeper.left(asked.number);
            }
        }
    }

    fn the_leaves_have_changed(&mut self) {
        self.take_back_the_captures();
        self.offer_what_was_waited_for();
    }
}

impl Dispatch<VdeCapturesV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &VdeCapturesV1,
        request: vde_captures_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let vde_captures_v1::Request::Answer { asked, may } = request else {
            return;
        };

        if shell.leaves.keeper.as_ref() != Some(raw) {
            return;
        }

        let known = shell
            .leaves
            .asked
            .iter_mut()
            .find(|known| known.number == asked);

        if let Some(known) = known {
            known.leave = if may == 0 {
                Leave::Refused
            } else {
                Leave::Given
            };
            shell.the_leaves_have_changed();
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &VdeCapturesV1, (): &()) {
        shell.leaves.keeper.take_if(|keeper| keeper == raw);
    }
}
