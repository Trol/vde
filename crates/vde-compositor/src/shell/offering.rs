use std::{fmt, time::Duration};

use vde_config::{Kind, Offered, Permitted, Protocol};
use vde_protocol::x11::server::vde_x11_v1::VdeX11V1;
use wayland_protocols::{
    ext::workspace::v1::server::ext_workspace_manager_v1::ExtWorkspaceManagerV1,
    wp::security_context::v1::server::wp_security_context_manager_v1::WpSecurityContextManagerV1,
    xwayland::shell::v1::server::xwayland_shell_v1::XwaylandShellV1,
};
use wayland_protocols_wlr::{
    foreign_toplevel::v1::server::zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1,
    output_management::v1::server::zwlr_output_manager_v1::ZwlrOutputManagerV1,
};
use wayland_server::{
    Client, DisplayHandle, GlobalDispatch, Resource,
    backend::{GlobalId, ObjectId},
};

use super::{Shell, sandbox::Guest};

const UNTIL_ALL_KNOW: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    Everybody,
    Trusted,
    Parts,
    Own,
    Programs,
    X11,
    Sandboxed,
}

#[derive(Debug)]
pub enum Withdrawn {
    Global(GlobalId),
    Pager(ExtWorkspaceManagerV1),
    Arranger(ZwlrOutputManagerV1),
    WindowManager(ZwlrForeignToplevelManagerV1),
}

type Maker = Box<dyn Fn(&DisplayHandle, Audience) -> GlobalId>;

struct Shelf {
    protocol: &'static Protocol,
    make: Maker,
    programs: Option<GlobalId>,
    sandboxed: Option<GlobalId>,
}

#[derive(Debug, Default)]
pub struct Offering {
    permitted: Permitted,
    shelves: Vec<Shelf>,
    withdrawn: Vec<(Duration, Withdrawn)>,
}

impl Withdrawn {
    fn is(&self, object: &ObjectId) -> bool {
        match self {
            Self::Global(_) => false,
            Self::Pager(pager) => pager.id() == *object,
            Self::Arranger(manager) => manager.id() == *object,
            Self::WindowManager(manager) => manager.id() == *object,
        }
    }
}

impl Audience {
    pub fn holds(self, client: &Client) -> bool {
        let Some(&guest) = client.get_data::<Guest>() else {
            return false;
        };

        match self {
            Self::Everybody => true,
            Self::Trusted => guest != Guest::Sandboxed,
            Self::Parts => guest == Guest::Part,
            Self::Own => matches!(guest, Guest::Part | Guest::Helper),
            Self::Programs => matches!(guest, Guest::Program | Guest::X11),
            Self::X11 => guest == Guest::X11,
            Self::Sandboxed => guest == Guest::Sandboxed,
        }
    }

    fn of_what_is_needed(interface: &str) -> Self {
        if interface == WpSecurityContextManagerV1::interface().name {
            Self::Trusted
        } else if interface == VdeX11V1::interface().name {
            Self::Parts
        } else if interface == XwaylandShellV1::interface().name {
            Self::X11
        } else if Protocol::named(interface).is_none() {
            Self::Own
        } else if interface == vde_protocol::server::vde_shell_v1::VdeShellV1::interface().name {
            Self::Parts
        } else {
            Self::Everybody
        }
    }
}

impl fmt::Debug for Shelf {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Shelf")
            .field("interface", &self.protocol.interface)
            .field("programs", &self.programs)
            .field("sandboxed", &self.sandboxed)
            .finish_non_exhaustive()
    }
}

impl Shelf {
    fn follow(
        &mut self,
        handle: &DisplayHandle,
        offered: Offered,
        mut withdraw: impl FnMut(GlobalId),
    ) {
        let audiences = [
            (
                &mut self.programs,
                offered != Offered::Nobody,
                Audience::Programs,
            ),
            (
                &mut self.sandboxed,
                offered == Offered::Everybody,
                Audience::Sandboxed,
            ),
        ];

        for (global, is_wanted, audience) in audiences {
            match global.take() {
                None if is_wanted => *global = Some((self.make)(handle, audience)),

                Some(gone) if !is_wanted => {
                    handle.disable_global::<Shell>(gone.clone());
                    withdraw(gone);
                }

                kept => *global = kept,
            }
        }
    }
}

impl Offering {
    pub fn over(permitted: Permitted) -> Self {
        Self {
            permitted,
            ..Self::default()
        }
    }

    pub fn offer<I>(&mut self, handle: &DisplayHandle, version: u32)
    where
        I: Resource + 'static,
        Shell: GlobalDispatch<I, Audience>,
    {
        self.offer_with::<I, Audience>(handle, version, |audience| audience);
    }

    pub fn offer_with<I, U>(
        &mut self,
        handle: &DisplayHandle,
        version: u32,
        data: impl Fn(Audience) -> U + 'static,
    ) where
        I: Resource + 'static,
        U: Send + Sync + 'static,
        Shell: GlobalDispatch<I, U>,
    {
        let make = move |handle: &DisplayHandle, audience| {
            handle.create_global::<Shell, I, U>(version, data(audience))
        };
        let interface = I::interface().name;
        let Some(protocol) = Protocol::named(interface).filter(|known| known.kind != Kind::Needed)
        else {
            make(handle, Audience::of_what_is_needed(interface));
            return;
        };

        make(handle, Audience::Own);

        let mut shelf = Shelf {
            protocol,
            make: Box::new(make),
            programs: None,
            sandboxed: None,
        };

        shelf.follow(handle, self.permitted.offered(protocol), drop);
        self.shelves.push(shelf);
    }

    pub fn lets(&self, guest: Guest, interface: &str) -> bool {
        let Some(protocol) = Protocol::named(interface) else {
            return false;
        };

        match guest {
            Guest::Part | Guest::Helper => true,
            Guest::Program | Guest::X11 => self.permitted.offered(protocol) != Offered::Nobody,
            Guest::Sandboxed => self.permitted.offered(protocol) == Offered::Everybody,
        }
    }

    pub fn withdraw(&mut self, since: Duration, what: Withdrawn) {
        self.withdrawn.push((since, what));
    }

    pub fn keeps_back(&mut self, raw: &impl Resource) {
        self.withdrawn.retain(|(_, what)| !what.is(&raw.id()));
    }

    pub fn forgets_next(&self) -> Option<Duration> {
        self.withdrawn
            .iter()
            .map(|(since, _)| *since + UNTIL_ALL_KNOW)
            .min()
    }
}

impl Shell {
    pub fn offers(&mut self, permitted: Permitted) {
        let Offering {
            permitted: held,
            shelves,
            withdrawn,
        } = &mut self.offering;

        *held = permitted;

        for shelf in shelves {
            shelf.follow(&self.handle, held.offered(shelf.protocol), |gone| {
                withdrawn.push((self.now, Withdrawn::Global(gone)));
            });
        }

        self.take_back_the_captures();
        self.take_back_the_lists_of_windows();
        self.take_back_the_clipboard();
        self.take_back_the_layers();
        self.take_back_the_desktops();
        self.take_back_the_arranging();
        self.take_back_the_virtual_pointers();
        self.take_back_the_power();
        self.take_back_the_input_methods();
        self.take_back_the_virtual_keyboards();
    }

    pub(super) fn lets<I: Resource>(&self, client: &Client) -> bool {
        client
            .get_data::<Guest>()
            .is_some_and(|guest| self.offering.lets(*guest, I::interface().name))
    }

    pub(super) fn still_lets<I: Resource>(&self, object: &impl Resource) -> bool {
        object
            .client()
            .is_some_and(|client| self.lets::<I>(&client))
    }

    pub(super) fn forget_what_was_withdrawn(&mut self) {
        let now = self.now;

        for (_, what) in self
            .offering
            .withdrawn
            .extract_if(.., |(since, _)| *since + UNTIL_ALL_KNOW <= now)
        {
            match what {
                Withdrawn::Global(global) => self.handle.remove_global::<Self>(global),
                Withdrawn::Pager(pager) => pager.finished(),
                Withdrawn::Arranger(manager) => manager.finished(),
                Withdrawn::WindowManager(manager) => manager.finished(),
            }
        }
    }
}
