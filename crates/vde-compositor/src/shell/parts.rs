use vde_core::{Edge, Point, Rect, Scale, Size};
use vde_protocol::server::{
    vde_shell_surface_v1::{self, VdeShellSurfaceV1},
    vde_shell_v1::{self, VdeShellV1},
};
use vde_wm::Placement;
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
    backend::{ClientData, ClientId},
    protocol::{wl_output::WlOutput, wl_surface::WlSurface},
};

use super::{
    Placed, Shell,
    screens::Screen,
    shifted,
    surface::{Role, SurfaceId},
};

#[derive(Clone, Copy, Debug)]
pub struct Guest {
    pub is_a_part: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Ground,
    Edge,
    Corner,
    Above,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Station {
    Wallpaper,
    Panel { edge: Edge, thickness: i32 },
    Notices,
    Overlay,
}

#[derive(Debug)]
pub struct ShellPart {
    surface: SurfaceId,
    screen: String,
    station: Station,
    raw: VdeShellSurfaceV1,
    told: Vec<(u32, Size)>,
    is_accepted: bool,
    is_shown: bool,
}

impl ClientData for Guest {}

impl Station {
    const fn layer(self) -> Layer {
        match self {
            Self::Wallpaper => Layer::Ground,
            Self::Panel { .. } => Layer::Edge,
            Self::Notices => Layer::Corner,
            Self::Overlay => Layer::Above,
        }
    }
}

impl ShellPart {
    fn accept(&mut self, serial: u32) -> bool {
        let Some(at) = self.told.iter().position(|(told, _)| *told == serial) else {
            return false;
        };

        self.told.drain(..at);
        self.is_accepted = true;
        true
    }

    fn leaves_free(&self, free: Rect) -> Rect {
        match self.station {
            Station::Panel { edge, thickness } => free.without(edge, thickness),
            Station::Wallpaper | Station::Notices | Station::Overlay => free,
        }
    }

    fn area(&self, whole: Rect, free: Rect) -> Rect {
        match self.station {
            Station::Wallpaper => whole,
            Station::Notices | Station::Overlay => free,
            Station::Panel { edge, thickness } => along(free, edge, thickness),
        }
    }
}

impl Shell {
    pub(super) fn free_on(&self, screen: &Screen) -> Rect {
        self.parts
            .iter()
            .filter(|part| part.is_shown && part.screen == screen.shown.name)
            .fold(screen.area, |free, part| part.leaves_free(free))
    }

    pub(super) fn free_at_home(&self) -> Rect {
        self.screens
            .first()
            .map_or_else(Rect::default, |screen| self.free_on(screen))
    }

    pub(super) fn covers_the_panels(&self) -> bool {
        self.desktop
            .focused()
            .is_some_and(|window| window.placement == Placement::Fullscreen)
    }

    pub(super) fn overlay(&self) -> Option<SurfaceId> {
        self.parts
            .iter()
            .rfind(|part| part.is_shown && part.station == Station::Overlay)
            .map(|part| part.surface)
    }

    pub(super) fn scale_of_a_part(&self, id: SurfaceId) -> Option<Scale> {
        let part = self.parts.iter().find(|part| part.surface == id)?;

        self.screen_named(&part.screen)
            .map(|screen| screen.shown.scale)
    }

    pub(super) fn place_parts(&self, layer: Layer, placed: &mut Vec<Placed>) {
        for part in &self.parts {
            if !part.is_shown || part.station.layer() != layer {
                continue;
            }

            if let Some(origin) = self.origin_of_a_part(part.surface) {
                self.place(part.surface, origin, placed);
            }

            for popup in self.popups.iter().filter(|popup| popup.is_shown) {
                if self.root_of(popup.surface) == part.surface
                    && let Some(at) = self.origin_of(popup.surface)
                {
                    self.place(popup.surface, shifted(at, popup.geometry), placed);
                }
            }
        }
    }

    pub(super) fn origin_of_a_part(&self, id: SurfaceId) -> Option<Point> {
        let part = self
            .parts
            .iter()
            .find(|part| part.surface == id && part.is_shown)?;
        let (area, size) = (self.area_of_a_part(part)?, self.size_of(id)?);

        Some(match part.station {
            Station::Overlay => centred(size, area),
            Station::Notices => Point {
                x: area.right() - size.width,
                ..area.origin
            },
            Station::Wallpaper | Station::Panel { .. } => area.origin,
        })
    }

    pub(super) fn settle_part(&mut self, id: SurfaceId) {
        let has_a_picture = self.size_of(id).is_some();
        let Some(part) = self.parts.iter_mut().find(|part| part.surface == id) else {
            return;
        };

        if has_a_picture && !part.is_accepted {
            part.raw.post_error(
                vde_shell_surface_v1::Error::Unconfigured,
                "a part has a picture only after it was told its size",
            );
            return;
        }

        let was_shown = std::mem::replace(&mut part.is_shown, has_a_picture);
        let has_come = !was_shown && has_a_picture && part.station == Station::Overlay;

        if was_shown && !has_a_picture {
            part.told.clear();
            part.is_accepted = false;
        } else if part.told.is_empty() {
            self.tell_a_part(id);
        }

        if was_shown != has_a_picture {
            self.settle_the_parts();
            self.tell_windows();
        }

        if has_come {
            self.type_what_was_typed_ahead();
        }
    }

    pub(super) fn settle_the_parts(&mut self) {
        let screens = &self.screens;
        let gone = self.parts.extract_if(.., |part| {
            !screens
                .iter()
                .any(|screen| screen.shown.name == part.screen)
        });

        for part in gone {
            part.raw.closed();
        }

        let known: Vec<SurfaceId> = self
            .parts
            .iter()
            .filter(|part| !part.told.is_empty())
            .map(|part| part.surface)
            .collect();

        for part in known {
            self.tell_a_part(part);
        }

        self.is_stale = true;
    }

    pub(super) fn leave_a_part(&mut self, id: SurfaceId) {
        let Some(at) = self.parts.iter().position(|part| part.surface == id) else {
            return;
        };

        self.dismiss_those_of(id);

        let left = self.parts.remove(at);

        if left.station == Station::Overlay {
            self.forget_what_was_typed_ahead();
        }

        if left.is_shown {
            self.settle_the_parts();
            self.tell_windows();
        }
    }

    pub(super) fn close_the_overlay(&mut self) -> bool {
        let Some(at) = self
            .parts
            .iter()
            .rposition(|part| part.station == Station::Overlay)
        else {
            return false;
        };

        self.dismiss_those_of(self.parts[at].surface);
        self.parts.remove(at).raw.closed();
        self.forget_what_was_typed_ahead();
        self.is_stale = true;
        self.focus();
        true
    }

    fn screen_named(&self, name: &str) -> Option<&Screen> {
        self.screens.iter().find(|screen| screen.shown.name == name)
    }

    fn area_of_a_part(&self, wanted: &ShellPart) -> Option<Rect> {
        let screen = self.screen_named(&wanted.screen)?;
        let is_a_panel = wanted.station.layer() == Layer::Edge;
        let free = self
            .parts
            .iter()
            .take_while(|part| !is_a_panel || part.surface != wanted.surface)
            .filter(|part| part.is_shown && part.screen == wanted.screen)
            .fold(screen.area, |free, part| part.leaves_free(free));

        Some(wanted.area(screen.area, free))
    }

    fn tell_a_part(&mut self, id: SurfaceId) {
        let serial = self.next_serial();
        let Some(at) = self.parts.iter().position(|part| part.surface == id) else {
            return;
        };
        let Some(area) = self.area_of_a_part(&self.parts[at]) else {
            return;
        };
        let part = &mut self.parts[at];

        if part.told.last().is_some_and(|(_, told)| *told == area.size) {
            return;
        }

        part.raw.configure(
            serial,
            area.size.width.unsigned_abs(),
            area.size.height.unsigned_abs(),
        );
        part.told.push((serial, area.size));
        self.tell_likely_scale(id);
    }

    fn take_a_part(
        &mut self,
        raw: &VdeShellV1,
        made: VdeShellSurfaceV1,
        (surface, output): (&WlSurface, &WlOutput),
        station: Station,
    ) {
        let Some(&id) = surface.data::<SurfaceId>() else {
            return;
        };
        let Some(known) = self.surfaces.get_mut(&id) else {
            return;
        };
        let is_free = matches!(known.role, None | Some(Role::ShellPart))
            && known.shell.is_none()
            && !self.parts.iter().any(|part| part.surface == id);

        if !is_free {
            raw.post_error(
                vde_shell_v1::Error::Role,
                "the surface is something else already",
            );
            return;
        }

        known.role = Some(Role::ShellPart);

        let screen = output.data::<String>().cloned().unwrap_or_default();

        if self.screen_named(&screen).is_none() {
            made.closed();
            return;
        }

        self.parts.push(ShellPart {
            surface: id,
            screen,
            station,
            raw: made,
            told: Vec::new(),
            is_accepted: false,
            is_shown: false,
        });
    }
}

fn along(free: Rect, edge: Edge, thickness: i32) -> Rect {
    let left = free.without(edge, thickness);
    let origin = Point {
        x: if edge == Edge::Right {
            left.right()
        } else {
            free.origin.x
        },
        y: if edge == Edge::Bottom {
            left.bottom()
        } else {
            free.origin.y
        },
    };
    let size = match edge {
        Edge::Top | Edge::Bottom => Size {
            height: free.size.height - left.size.height,
            ..free.size
        },
        Edge::Left | Edge::Right => Size {
            width: free.size.width - left.size.width,
            ..free.size
        },
    };

    Rect { origin, size }
}

const fn centred(size: Size, within: Rect) -> Point {
    Point {
        x: within.origin.x + (within.size.width - size.width) / 2,
        y: within.origin.y + (within.size.height - size.height) / 2,
    }
}

const fn edge_of(edge: vde_shell_v1::Edge) -> Option<Edge> {
    match edge {
        vde_shell_v1::Edge::Top => Some(Edge::Top),
        vde_shell_v1::Edge::Bottom => Some(Edge::Bottom),
        vde_shell_v1::Edge::Left => Some(Edge::Left),
        vde_shell_v1::Edge::Right => Some(Edge::Right),
        _ => None,
    }
}

impl GlobalDispatch<VdeShellV1, ()> for Shell {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<VdeShellV1>,
        (): &(),
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
    }

    fn can_view(client: Client, (): &()) -> bool {
        client
            .get_data::<Guest>()
            .is_some_and(|guest| guest.is_a_part)
    }
}

impl Dispatch<VdeShellV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &VdeShellV1,
        request: vde_shell_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            vde_shell_v1::Request::GetPanel {
                id,
                surface,
                output,
                edge,
                thickness,
            } => {
                let made = data.init(id, surface.data::<SurfaceId>().copied());
                let known = match edge {
                    WEnum::Value(edge) => edge_of(edge),
                    WEnum::Unknown(_) => None,
                };
                let Some(edge) = known else {
                    raw.post_error(vde_shell_v1::Error::Edge, "there is no such edge");
                    return;
                };
                let thickness = i32::try_from(thickness).unwrap_or(i32::MAX);

                shell.take_a_part(
                    raw,
                    made,
                    (&surface, &output),
                    Station::Panel { edge, thickness },
                );
            }

            vde_shell_v1::Request::GetWallpaper {
                id,
                surface,
                output,
            } => {
                let made = data.init(id, surface.data::<SurfaceId>().copied());

                shell.take_a_part(raw, made, (&surface, &output), Station::Wallpaper);
            }

            vde_shell_v1::Request::GetOverlay {
                id,
                surface,
                output,
            } => {
                let made = data.init(id, surface.data::<SurfaceId>().copied());

                shell.take_a_part(raw, made, (&surface, &output), Station::Overlay);
            }

            vde_shell_v1::Request::GetNotices {
                id,
                surface,
                output,
            } => {
                let made = data.init(id, surface.data::<SurfaceId>().copied());

                shell.take_a_part(raw, made, (&surface, &output), Station::Notices);
            }

            vde_shell_v1::Request::GetLauncher { id } => {
                let made = data.init(id, ());

                shell.let_launch(made);
            }

            vde_shell_v1::Request::OpenLauncher => shell.open_the_launcher(),

            vde_shell_v1::Request::GetWindows { id } => {
                let made = data.init(id, ());

                shell.let_watch(made);
            }

            _ => {}
        }
    }
}

impl Dispatch<VdeShellSurfaceV1, Option<SurfaceId>> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &VdeShellSurfaceV1,
        request: vde_shell_surface_v1::Request,
        _: &Option<SurfaceId>,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let Some(part) = shell.parts.iter_mut().find(|part| part.raw == *raw) else {
            return;
        };

        match request {
            vde_shell_surface_v1::Request::AckConfigure { serial } if !part.accept(serial) => {
                raw.post_error(
                    vde_shell_surface_v1::Error::Serial,
                    "the part was never told that",
                );
            }

            vde_shell_surface_v1::Request::GetPopup { popup } => {
                let of = part.surface;

                shell.give_to_a_part(&popup, of);
            }

            _ => {}
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &VdeShellSurfaceV1, id: &Option<SurfaceId>) {
        let is_kept = shell.parts.iter().any(|part| part.raw == *raw);

        if let Some(id) = id.filter(|_| is_kept) {
            shell.leave_a_part(id);
        }
    }
}
