use vde_core::{Rect, Size};
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    protocol::{wl_seat::WlSeat, wl_surface::WlSurface},
};
use wayland_protocols::xdg::shell::client::{
    xdg_popup::{self, XdgPopup},
    xdg_positioner::{Anchor, ConstraintAdjustment, Gravity, XdgPositioner},
    xdg_surface::XdgSurface,
    xdg_wm_base::XdgWmBase,
};

use crate::{Event, state::State, station::Frame};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub beside: Rect,
    pub size: Size,
}

#[derive(Clone, Debug)]
pub(crate) struct Raised {
    pub shell: XdgSurface,
    pub popup: XdgPopup,
}

impl Spot {
    pub(crate) fn taken(
        self,
        (of, pressed): (&Frame, u32),
        surface: &WlSurface,
        (base, seat): (&XdgWmBase, &WlSeat),
        queue: &QueueHandle<State>,
    ) -> Raised {
        let shell = base.get_xdg_surface(surface, queue, ());
        let positioner = base.create_positioner(queue, ());
        let Self { beside, size } = self;

        positioner.set_size(size.width.max(1), size.height.max(1));
        positioner.set_anchor_rect(
            beside.origin.x,
            beside.origin.y,
            beside.size.width.max(1),
            beside.size.height.max(1),
        );
        positioner.set_anchor(Anchor::BottomLeft);
        positioner.set_gravity(Gravity::BottomRight);
        positioner.set_constraint_adjustment(ConstraintAdjustment::all());

        let parent = match of {
            Frame::Window(window) => Some(window),
            Frame::Popup(raised) => Some(&raised.shell),
            Frame::Part(_) => None,
        };
        let popup = shell.get_popup(parent, &positioner, queue, ());

        if let Frame::Part(part) = of {
            part.get_popup(&popup);
        }

        popup.grab(seat, pressed);
        positioner.destroy();
        Raised { shell, popup }
    }
}

impl Dispatch<XdgPopup, ()> for State {
    fn event(
        state: &mut Self,
        _: &XdgPopup,
        event: xdg_popup::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_popup::Event::Configure {
                x,
                y,
                width,
                height,
            } => state.is_put_at(Rect::new(x, y, width, height)),

            xdg_popup::Event::PopupDone => {
                state.is_configured = true;
                state.events.push(Event::CloseAsked);
            }

            _ => {}
        }
    }
}

delegate_noop!(State: XdgPositioner);
