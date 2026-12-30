use std::time::Duration;

use vde_core::{Point, Rect};
use wayland_protocols::wp::{
    pointer_constraints::zv1::server::{
        zwp_confined_pointer_v1::{self, ZwpConfinedPointerV1},
        zwp_locked_pointer_v1::{self, ZwpLockedPointerV1},
        zwp_pointer_constraints_v1::{self, Lifetime, ZwpPointerConstraintsV1},
    },
    pointer_warp::v1::server::wp_pointer_warp_v1::{self, WpPointerWarpV1},
    relative_pointer::zv1::server::{
        zwp_relative_pointer_manager_v1::{self, ZwpRelativePointerManagerV1},
        zwp_relative_pointer_v1::{self, ZwpRelativePointerV1},
    },
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, Resource, WEnum,
    backend::ClientId,
    protocol::{wl_region::WlRegion, wl_surface::WlSurface},
};

use super::{
    Shell,
    seat::finish,
    surface::{Region, SurfaceId},
};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Holder {
    Locks(ZwpLockedPointerV1),
    Confines(ZwpConfinedPointerV1),
}

#[derive(Debug)]
struct Hold {
    by: Holder,
    surface: SurfaceId,
    within: Option<Region>,
    returns: bool,
    is_active: bool,
    is_over: bool,
    left_at: Option<(f64, f64)>,
}

#[derive(Debug, Default)]
pub struct Pointers {
    relatives: Vec<ZwpRelativePointerV1>,
    holds: Vec<Hold>,
}

impl Holder {
    fn begins(&self) {
        match self {
            Self::Locks(raw) => raw.locked(),
            Self::Confines(raw) => raw.confined(),
        }
    }

    fn ends(&self) {
        match self {
            Self::Locks(raw) => raw.unlocked(),
            Self::Confines(raw) => raw.unconfined(),
        }
    }
}

impl Hold {
    fn holds(&self, (x, y): (f64, f64)) -> bool {
        self.within.as_ref().is_none_or(|region| {
            region.holds(Point {
                x: x.floor() as i32,
                y: y.floor() as i32,
            })
        })
    }
}

impl Shell {
    pub(super) fn moves_by(&self, (right, down): (f64, f64), bare: (f64, f64), at: Duration) {
        let Some(surface) = self.seat.pointed_at.and_then(|id| self.surfaces.get(&id)) else {
            return;
        };
        let at = at.as_micros() as u64;

        for relative in &self.pointers.relatives {
            if relative.id().same_client_as(&surface.raw.id()) {
                relative.relative_motion((at >> 32) as u32, at as u32, right, down, bare.0, bare.1);
            }
        }
    }

    pub(super) fn is_the_pointer_locked(&self) -> bool {
        self.pointers
            .holds
            .iter()
            .any(|hold| hold.is_active && matches!(hold.by, Holder::Locks(_)))
    }

    pub(super) fn frame_the_pointers(&self) {
        if let Some(surface) = self.seat.pointed_at.and_then(|id| self.surfaces.get(&id)) {
            self.pointers_of(&surface.raw).for_each(finish);
        }
    }

    pub(super) fn confined(&self, from: (f64, f64), to: (f64, f64)) -> (f64, f64) {
        let hold = self
            .pointers
            .holds
            .iter()
            .find(|hold| hold.is_active && matches!(hold.by, Holder::Confines(_)));
        let Some((hold, area)) = hold.and_then(|hold| Some((hold, self.where_is(hold.surface)?)))
        else {
            return to;
        };
        let origin = (f64::from(area.origin.x), f64::from(area.origin.y));
        let inside = kept_within(area, to);

        [inside, (inside.0, from.1), (from.0, inside.1)]
            .into_iter()
            .find(|(x, y)| hold.holds((x - origin.0, y - origin.1)))
            .unwrap_or(from)
    }

    pub(super) fn hold_the_pointer(&mut self) {
        if self.pointers.holds.is_empty() {
            return;
        }

        let mut holds = std::mem::take(&mut self.pointers.holds);
        let pointed_at = self.seat.pointed_at;
        let place = self.place_within(pointed_at);
        let mut left_at = None;

        for hold in &mut holds {
            let is_wanted = pointed_at == Some(hold.surface)
                && self.seat.typed_into.is_some_and(|typed_into| {
                    self.root_of(typed_into) == self.root_of(hold.surface)
                });

            if hold.is_active && !is_wanted {
                hold.is_active = false;
                hold.is_over = !hold.returns;
                hold.by.ends();
                left_at = hold.left_at.map(|at| (hold.surface, at));
            } else if is_wanted && !hold.is_active && !hold.is_over && hold.holds(place) {
                hold.is_active = true;
                hold.by.begins();
            }
        }

        self.pointers.holds = holds;

        if let Some((surface, at)) = left_at {
            self.put_the_pointer(surface, at);
        }
    }

    fn put_the_pointer(&mut self, surface: SurfaceId, (x, y): (f64, f64)) {
        let Some(area) = self.where_is(surface) else {
            return;
        };
        let is_on_it = x >= 0.0
            && y >= 0.0
            && x < f64::from(area.size.width)
            && y < f64::from(area.size.height);

        if is_on_it {
            self.seat
                .put((f64::from(area.origin.x) + x, f64::from(area.origin.y) + y));
            self.has_the_pointer_moved = true;
            self.is_stale = true;
        }
    }

    fn where_is(&self, surface: SurfaceId) -> Option<Rect> {
        self.placed()
            .iter()
            .find(|placed| placed.surface == surface)
            .map(|placed| placed.area)
    }

    pub(super) fn holds_without(&mut self, gone: SurfaceId) {
        self.pointers.holds.retain(|hold| hold.surface != gone);
    }

    fn region_of(&self, region: Option<&WlRegion>) -> Option<Region> {
        region.map(|region| self.regions.get(region).cloned().unwrap_or_default())
    }

    fn is_held_already(&self, surface: SurfaceId) -> bool {
        self.pointers
            .holds
            .iter()
            .any(|hold| hold.surface == surface && !hold.is_over)
    }

    fn hold_by(
        &mut self,
        by: Holder,
        surface: Option<SurfaceId>,
        region: Option<&WlRegion>,
        lifetime: WEnum<Lifetime>,
    ) {
        let Some(surface) = surface else {
            return;
        };

        self.pointers.holds.push(Hold {
            by,
            surface,
            within: self.region_of(region),
            returns: lifetime == WEnum::Value(Lifetime::Persistent),
            is_active: false,
            is_over: false,
            left_at: None,
        });
        self.hold_the_pointer();
    }

    fn held_by(&mut self, by: &Holder) -> Option<&mut Hold> {
        self.pointers.holds.iter_mut().find(|hold| hold.by == *by)
    }

    fn let_go_by(&mut self, by: &Holder) {
        let Some(at) = self.pointers.holds.iter().position(|hold| hold.by == *by) else {
            return;
        };
        let hold = self.pointers.holds.remove(at);

        if let Some(at) = hold.left_at.filter(|_| hold.is_active) {
            self.put_the_pointer(hold.surface, at);
        }
    }
}

fn id_of(surface: &WlSurface) -> Option<SurfaceId> {
    surface.data::<SurfaceId>().copied()
}

impl Dispatch<ZwpPointerConstraintsV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        constraints: &ZwpPointerConstraintsV1,
        request: zwp_pointer_constraints_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let (by, surface, region, lifetime) = match request {
            zwp_pointer_constraints_v1::Request::LockPointer {
                id,
                surface,
                region,
                lifetime,
                ..
            } => (
                Holder::Locks(data.init(id, ())),
                id_of(&surface),
                region,
                lifetime,
            ),

            zwp_pointer_constraints_v1::Request::ConfinePointer {
                id,
                surface,
                region,
                lifetime,
                ..
            } => (
                Holder::Confines(data.init(id, ())),
                id_of(&surface),
                region,
                lifetime,
            ),

            _ => return,
        };

        if surface.is_some_and(|surface| shell.is_held_already(surface)) {
            constraints.post_error(
                zwp_pointer_constraints_v1::Error::AlreadyConstrained,
                "the pointer is held there already",
            );
        } else {
            shell.hold_by(by, surface, region.as_ref(), lifetime);
        }
    }
}

impl Dispatch<ZwpLockedPointerV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &ZwpLockedPointerV1,
        request: zwp_locked_pointer_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let by = Holder::Locks(raw.clone());

        match request {
            zwp_locked_pointer_v1::Request::SetCursorPositionHint {
                surface_x,
                surface_y,
            } => {
                if let Some(hold) = shell.held_by(&by) {
                    hold.left_at = Some((surface_x, surface_y));
                }
            }

            zwp_locked_pointer_v1::Request::SetRegion { region } => {
                let within = shell.region_of(region.as_ref());

                if let Some(hold) = shell.held_by(&by) {
                    hold.within = within;
                    shell.hold_the_pointer();
                }
            }

            _ => {}
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &ZwpLockedPointerV1, (): &()) {
        shell.let_go_by(&Holder::Locks(raw.clone()));
    }
}

impl Dispatch<ZwpConfinedPointerV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &ZwpConfinedPointerV1,
        request: zwp_confined_pointer_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let zwp_confined_pointer_v1::Request::SetRegion { region } = request {
            let within = shell.region_of(region.as_ref());

            if let Some(hold) = shell.held_by(&Holder::Confines(raw.clone())) {
                hold.within = within;
                shell.hold_the_pointer();
            }
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &ZwpConfinedPointerV1, (): &()) {
        shell.let_go_by(&Holder::Confines(raw.clone()));
    }
}

impl Dispatch<ZwpRelativePointerManagerV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        _: &ZwpRelativePointerManagerV1,
        request: zwp_relative_pointer_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let zwp_relative_pointer_manager_v1::Request::GetRelativePointer { id, .. } = request {
            shell.pointers.relatives.push(data.init(id, ()));
        }
    }
}

impl Dispatch<ZwpRelativePointerV1, ()> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ZwpRelativePointerV1,
        _: zwp_relative_pointer_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &ZwpRelativePointerV1, (): &()) {
        shell.pointers.relatives.retain(|known| known != raw);
    }
}

impl Dispatch<WpPointerWarpV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        _: &WpPointerWarpV1,
        request: wp_pointer_warp_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let wp_pointer_warp_v1::Request::WarpPointer { surface, x, y, .. } = request
            && let Some(id) = id_of(&surface)
            && shell.seat.pointed_at == Some(id)
            && !shell.is_the_pointer_locked()
        {
            shell.put_the_pointer(id, (x, y));
            shell.point_where_it_is();
        }
    }
}

fn kept_within(area: Rect, (x, y): (f64, f64)) -> (f64, f64) {
    let least = (f64::from(area.origin.x), f64::from(area.origin.y));
    let most = (
        f64::from(area.right()) - 1.0,
        f64::from(area.bottom()) - 1.0,
    );

    (x.min(most.0).max(least.0), y.min(most.1).max(least.1))
}

#[cfg(test)]
mod tests {
    use vde_core::{Point, Rect, Size};

    use super::kept_within;

    #[test]
    fn a_pointer_is_kept_even_within_what_is_less_than_a_pixel_large() {
        let area = |width, height| Rect {
            origin: Point { x: 10, y: 20 },
            size: Size { width, height },
        };

        assert_eq!(kept_within(area(5, 5), (99.0, 0.0)), (14.0, 20.0));
        assert_eq!(kept_within(area(0, 1), (99.0, 99.0)), (10.0, 20.0));
    }
}
