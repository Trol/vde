use vde_protocol::x11::client::vde_x11_drag_v1::VdeX11DragV1;
use wayland_client::protocol::{
    wl_data_device_manager::DndAction,
    wl_data_source::{self, WlDataSource},
};
use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection as _,
    errors::ReplyError,
    protocol::xproto::{
        Atom, AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _,
        CreateWindowAux, EventMask, PropMode, StackMode, Window, WindowClass,
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

use crate::{
    atoms::Atoms,
    desktop::{Desktop, Shelf},
    error::Result,
    selections::Selections,
};

const VERSION: u32 = 5;
const OLDEST: u32 = 3;
const IS_ACCEPTED: u32 = 1;
const FOUR_BYTES: u8 = 32;

#[derive(Debug)]
pub enum News {
    Outside(bool),
    Begins(VdeX11DragV1),
    Suggests(DndAction),
    Over(Window),
    Moves { at: (i32, i32), time: u32 },
    Leaves,
    LetGo { time: u32 },
    Of(WlDataSource, Fate),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    Accepted(bool),
    WillBe(DndAction),
    Taken,
    Refused,
}

#[derive(Clone, Copy, Debug)]
struct Aware {
    target: Window,
    through: Window,
    version: u32,
}

#[derive(Debug)]
struct ToX11 {
    raw: VdeX11DragV1,
    window: Window,
    aware: Option<Aware>,
    suggested: DndAction,
    is_accepted: bool,
    awaits_an_answer: bool,
    next: Option<((i32, i32), u32)>,
}

#[derive(Debug)]
struct FromX11 {
    from: Window,
    kinds: Vec<String>,
    source: Option<WlDataSource>,
    is_accepted: bool,
    action: DndAction,
    is_let_go: bool,
    was_taken: Option<bool>,
}

#[derive(Debug)]
pub struct Dragging {
    ours: Window,
    net: Window,
    to_x11: Option<ToX11>,
    let_go: Option<ToX11>,
    from_x11: Option<FromX11>,
}

pub struct Around<'a> {
    pub x11: &'a RustConnection,
    pub atoms: &'a Atoms,
    pub desktop: &'a mut Desktop,
    pub selections: &'a mut Selections,
}

impl Dragging {
    pub fn over(x11: &RustConnection, atoms: &Atoms, ours: Window, root: Window) -> Result<Self> {
        const AS_LARGE_AS_CAN_BE: u16 = 32767;

        let net = x11.generate_id()?;

        x11.create_window(
            0,
            net,
            root,
            0,
            0,
            AS_LARGE_AS_CAN_BE,
            AS_LARGE_AS_CAN_BE,
            0,
            WindowClass::INPUT_ONLY,
            x11rb::COPY_FROM_PARENT,
            &CreateWindowAux::new().override_redirect(1),
        )?;
        x11.change_property32(
            PropMode::REPLACE,
            net,
            atoms.XdndAware,
            AtomEnum::ATOM,
            &[VERSION],
        )?;

        Ok(Self {
            ours,
            net,
            to_x11: None,
            let_go: None,
            from_x11: None,
        })
    }

    pub const fn is_the_net(&self, window: Window) -> bool {
        self.net == window
    }

    pub fn is_owned(&mut self, around: &Around<'_>, owner: Window) {
        if owner == self.ours {
            return;
        }

        if owner != NONE {
            around.desktop.begins_to_drag();
        } else if self
            .from_x11
            .as_ref()
            .is_some_and(|carried| !carried.is_let_go)
        {
            self.is_carried_no_more();
        }
    }

    pub fn is_without(&mut self, window: Window) {
        let is_gone = |drag: &mut ToX11| drag.window == window;

        for gone in [self.to_x11.take_if(is_gone), self.let_go.take_if(is_gone)]
            .into_iter()
            .flatten()
        {
            gone.raw.destroy();
        }

        if self
            .from_x11
            .as_ref()
            .is_some_and(|carried| carried.from == window)
        {
            self.is_carried_no_more();
        }
    }

    pub fn hears(&mut self, around: &mut Around<'_>, news: News) -> Result<()> {
        match news {
            News::Outside(is_outside) => self.spreads_the_net(around, is_outside),
            News::Of(source, fate) => self.comes_to(around, &source, fate),

            News::Begins(raw) => {
                self.leaves_x11(around)?;
                self.to_x11 = Some(ToX11::of(raw));
                Ok(())
            }

            News::Suggests(action) => {
                if let Some(drag) = &mut self.to_x11 {
                    drag.suggested = action;
                }

                Ok(())
            }

            News::Over(window) => {
                if let Some(drag) = &mut self.to_x11 {
                    drag.window = window;
                    drag.aware = None;
                }

                around.x11.set_selection_owner(
                    self.ours,
                    around.atoms.XdndSelection,
                    CURRENT_TIME,
                )?;
                Ok(())
            }

            News::Moves { at, time } => match &mut self.to_x11 {
                Some(drag) => drag.moves(around, self.ours, at, time),
                None => Ok(()),
            },

            News::Leaves => self.leaves_x11(around),

            News::LetGo { time } => {
                if let Some(before) = self.let_go.take() {
                    before.raw.destroy();
                }

                if let Some(drag) = self.to_x11.take() {
                    if let Some(aware) = drag.aware.filter(|_| drag.is_accepted) {
                        aware.is_sent(around, around.atoms.XdndDrop, [self.ours, 0, time, 0, 0])?;
                        self.let_go = Some(drag);
                    } else {
                        drag.leaves(around, self.ours)?;
                    }
                }

                Ok(())
            }
        }
    }

    pub fn is_told(
        &mut self,
        around: &mut Around<'_>,
        message: &ClientMessageEvent,
    ) -> Result<bool> {
        let atoms = around.atoms;
        let data = message.data.as_data32();
        let kind = message.type_;

        if message.window == self.ours && kind == atoms.XdndStatus {
            self.is_answered(around, data)?;
        } else if message.window == self.ours && kind == atoms.XdndFinished {
            self.is_done(atoms, data);
        } else if message.window != self.net {
            return Ok(false);
        } else if kind == atoms.XdndEnter {
            self.enters(around, data)?;
        } else if kind == atoms.XdndPosition {
            self.is_moved(around, data)?;
        } else if kind == atoms.XdndLeave && self.carries_from(data[0]).is_some() {
            self.is_carried_no_more();
        } else if kind == atoms.XdndDrop
            && let Some(carried) = self.carries_from(data[0])
        {
            carried.is_let_go = true;
            self.ends_what_is_over(around)?;
        }

        Ok(true)
    }

    fn leaves_x11(&mut self, around: &Around<'_>) -> Result<()> {
        match self.to_x11.take() {
            Some(drag) => drag.leaves(around, self.ours),
            None => Ok(()),
        }
    }

    fn is_answered(
        &mut self,
        around: &mut Around<'_>,
        [target, flags, _, _, action]: [u32; 5],
    ) -> Result<()> {
        let Some(drag) = self
            .to_x11
            .as_mut()
            .filter(|drag| drag.aware.is_some_and(|aware| aware.target == target))
        else {
            return Ok(());
        };

        drag.is_accepted = flags & IS_ACCEPTED != 0;
        drag.awaits_an_answer = false;
        drag.raw.takes(if drag.is_accepted {
            action_named(around.atoms, action).bits()
        } else {
            DndAction::None.bits()
        });

        match drag.next.take() {
            Some((at, time)) => drag.moves(around, self.ours, at, time),
            None => Ok(()),
        }
    }

    fn is_done(&mut self, atoms: &Atoms, [target, flags, action, ..]: [u32; 5]) {
        const TELLS_WHETHER: u32 = 5;

        let Some(drag) = self
            .let_go
            .take_if(|drag| drag.aware.is_some_and(|aware| aware.target == target))
        else {
            return;
        };

        let tells = drag
            .aware
            .is_some_and(|aware| aware.version >= TELLS_WHETHER);
        let action = if !tells {
            DndAction::Copy
        } else if flags & IS_ACCEPTED == 0 {
            DndAction::None
        } else {
            action_named(atoms, action)
        };

        drag.raw.finish(action.bits());
        drag.raw.destroy();
    }

    fn spreads_the_net(&mut self, around: &Around<'_>, is_outside: bool) -> Result<()> {
        if is_outside {
            around.x11.configure_window(
                self.net,
                &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
            )?;
            around.x11.map_window(self.net)?;
        } else {
            around.x11.unmap_window(self.net)?;

            if self
                .from_x11
                .as_ref()
                .is_some_and(|carried| !carried.is_let_go)
            {
                self.is_carried_no_more();
            }
        }

        Ok(())
    }

    fn carries_from(&mut self, from: Window) -> Option<&mut FromX11> {
        self.from_x11
            .as_mut()
            .filter(|carried| carried.from == from)
    }

    fn enters(
        &mut self,
        around: &mut Around<'_>,
        [from, flags, first, second, third]: [u32; 5],
    ) -> Result<()> {
        const ARE_MORE_THAN_THREE: u32 = 1;

        let version = flags >> 24;

        self.is_carried_no_more();

        if version < OLDEST {
            return Ok(());
        }

        let kinds = if flags & ARE_MORE_THAN_THREE != 0 {
            atoms_in(around.x11, from, around.atoms.XdndTypeList)?
        } else {
            [first, second, third]
                .into_iter()
                .filter(|kind| *kind != NONE)
                .collect()
        };

        self.from_x11 = Some(FromX11 {
            from,
            kinds: around
                .selections
                .is_dragged(around.x11, around.atoms, &kinds)?,
            source: None,
            is_accepted: false,
            action: DndAction::None,
            is_let_go: false,
            was_taken: None,
        });
        Ok(())
    }

    fn is_moved(
        &mut self,
        around: &mut Around<'_>,
        [from, _, _, _, action]: [u32; 5],
    ) -> Result<()> {
        let net = self.net;
        let Some(carried) = self.carries_from(from) else {
            return Ok(());
        };

        if carried.source.is_none() && carried.was_taken.is_none() {
            let actions = atoms_in(around.x11, from, around.atoms.XdndActionList)?
                .into_iter()
                .chain([action])
                .map(|action| action_named(around.atoms, action))
                .fold(DndAction::None, |actions, action| actions | action);

            carried.source = around.desktop.carries(&carried.kinds, actions);
        }

        carried.answers(around, net)
    }

    fn comes_to(
        &mut self,
        around: &mut Around<'_>,
        source: &WlDataSource,
        fate: Fate,
    ) -> Result<()> {
        let net = self.net;
        let Some(carried) = self
            .from_x11
            .as_mut()
            .filter(|carried| carried.source.as_ref() == Some(source))
        else {
            return Ok(());
        };

        match fate {
            Fate::Accepted(is_accepted) => {
                carried.is_accepted = is_accepted;
                carried.answers(around, net)
            }

            Fate::WillBe(action) => {
                carried.action = action;
                carried.answers(around, net)
            }

            Fate::Taken | Fate::Refused => {
                carried.was_taken = Some(fate == Fate::Taken);
                around.x11.unmap_window(net)?;
                self.ends_what_is_over(around)
            }
        }
    }

    fn ends_what_is_over(&mut self, around: &Around<'_>) -> Result<()> {
        let is_over = |carried: &mut FromX11| carried.is_let_go && carried.was_taken.is_some();

        if let Some(carried) = self.from_x11.take_if(is_over) {
            let was_taken = carried.was_taken.unwrap_or_default();
            let action = if was_taken {
                named(around.atoms, carried.action)
            } else {
                NONE
            };

            sent(
                around.x11,
                (carried.from, carried.from),
                around.atoms.XdndFinished,
                [self.net, was_taken.into(), action, 0, 0],
            )?;

            if let Some(source) = carried.source {
                source.destroy();
            }
        }

        Ok(())
    }

    fn is_carried_no_more(&mut self) {
        if let Some(source) = self.from_x11.take().and_then(|carried| carried.source) {
            source.destroy();
        }
    }
}

impl FromX11 {
    fn answers(&self, around: &Around<'_>, net: Window) -> Result<()> {
        const EVERY_MOVE: u32 = 2;

        if self.is_let_go {
            return Ok(());
        }

        let is_accepted = self.is_accepted && !self.action.is_empty();
        let action = if is_accepted {
            named(around.atoms, self.action)
        } else {
            NONE
        };

        sent(
            around.x11,
            (self.from, self.from),
            around.atoms.XdndStatus,
            [net, u32::from(is_accepted) | EVERY_MOVE, 0, 0, action],
        )
    }
}

impl ToX11 {
    fn of(raw: VdeX11DragV1) -> Self {
        Self {
            raw,
            window: NONE,
            aware: None,
            suggested: DndAction::Copy,
            is_accepted: false,
            awaits_an_answer: false,
            next: None,
        }
    }

    fn moves(
        &mut self,
        around: &mut Around<'_>,
        ours: Window,
        (x, y): (i32, i32),
        time: u32,
    ) -> Result<()> {
        if self.window == NONE {
            return Ok(());
        }

        if self.aware.is_none() {
            self.aware = aware_at(around, self.window, (x, y))?;

            match self.aware {
                Some(aware) => aware.is_entered(around, ours)?,
                None => self.window = NONE,
            }
        }

        let Some(aware) = self.aware else {
            return Ok(());
        };

        if self.awaits_an_answer {
            self.next = Some(((x, y), time));
            return Ok(());
        }

        self.awaits_an_answer = true;
        aware.is_sent(
            around,
            around.atoms.XdndPosition,
            [
                ours,
                0,
                packed(x) << 16 | packed(y),
                time,
                named(around.atoms, self.suggested),
            ],
        )
    }

    fn leaves(self, around: &Around<'_>, ours: Window) -> Result<()> {
        if let Some(aware) = self.aware {
            aware.is_sent(around, around.atoms.XdndLeave, [ours, 0, 0, 0, 0])?;
        }

        self.raw.destroy();
        Ok(())
    }
}

impl Aware {
    fn is_sent(self, around: &Around<'_>, kind: Atom, data: [u32; 5]) -> Result<()> {
        sent(around.x11, (self.target, self.through), kind, data)
    }

    fn is_entered(self, around: &mut Around<'_>, ours: Window) -> Result<()> {
        const THREE: usize = 3;

        let Around {
            x11,
            atoms,
            desktop,
            selections,
        } = around;

        let kinds = selections.targets_of(x11, atoms, desktop.heard.kinds_on(Shelf::Dragged))?;

        x11.change_property32(
            PropMode::REPLACE,
            ours,
            atoms.XdndTypeList,
            AtomEnum::ATOM,
            &kinds,
        )?;

        let kind = |at: usize| kinds.get(at).copied().unwrap_or(NONE);
        let flags = self.version.min(VERSION) << 24 | u32::from(kinds.len() > THREE);

        let data = [ours, flags, kind(0), kind(1), kind(2)];

        self.is_sent(around, around.atoms.XdndEnter, data)
    }
}

fn aware_at(around: &Around<'_>, window: Window, at: (i32, i32)) -> Result<Option<Aware>> {
    const DEEPEST: usize = 16;

    let (x11, atoms) = (around.x11, around.atoms);
    let root = x11.setup().roots[0].root;
    let mut target = window;

    for _ in 0..DEEPEST {
        let proxy = atoms_in(x11, target, atoms.XdndProxy)?.first().copied();
        let through = match proxy {
            Some(proxy) if atoms_in(x11, proxy, atoms.XdndProxy)?.first() == Some(&proxy) => proxy,
            _ => target,
        };
        let version = atoms_in(x11, through, atoms.XdndAware)?.first().copied();

        if let Some(version) = version.filter(|version| *version >= OLDEST) {
            return Ok(Some(Aware {
                target,
                through,
                version,
            }));
        }

        let below = x11
            .translate_coordinates(root, target, packed(at.0) as i16, packed(at.1) as i16)?
            .reply();

        target = match below {
            Ok(below) if below.child != NONE => below.child,
            Ok(_) | Err(ReplyError::X11Error(_)) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
    }

    Ok(None)
}

fn atoms_in(x11: &RustConnection, window: Window, property: Atom) -> Result<Vec<Atom>> {
    const MOST: u32 = 256;

    let told = x11
        .get_property(false, window, property, AtomEnum::ANY, 0, MOST)?
        .reply();

    match told {
        Ok(told) => Ok(told.value32().into_iter().flatten().collect()),
        Err(ReplyError::X11Error(_)) => Ok(Vec::new()),
        Err(error) => Err(error.into()),
    }
}

fn sent(
    x11: &RustConnection,
    (window, through): (Window, Window),
    kind: Atom,
    data: [u32; 5],
) -> Result<()> {
    let message = ClientMessageEvent::new(FOUR_BYTES, window, kind, data);

    x11.send_event(false, through, EventMask::NO_EVENT, message)?;
    Ok(())
}

const fn packed(length: i32) -> u32 {
    length as u16 as u32
}

const fn named(atoms: &Atoms, action: DndAction) -> Atom {
    if action.contains(DndAction::Move) {
        atoms.XdndActionMove
    } else if action.contains(DndAction::Ask) {
        atoms.XdndActionAsk
    } else {
        atoms.XdndActionCopy
    }
}

const fn action_named(atoms: &Atoms, action: Atom) -> DndAction {
    if action == atoms.XdndActionMove {
        DndAction::Move
    } else {
        DndAction::Copy
    }
}

pub fn fate_told_by(event: &wl_data_source::Event) -> Option<Fate> {
    match event {
        wl_data_source::Event::Target { mime_type } => Some(Fate::Accepted(mime_type.is_some())),

        wl_data_source::Event::Action { dnd_action } => {
            Some(Fate::WillBe(dnd_action.into_result().ok()?))
        }

        wl_data_source::Event::DndFinished => Some(Fate::Taken),
        wl_data_source::Event::Cancelled => Some(Fate::Refused),
        _ => None,
    }
}
