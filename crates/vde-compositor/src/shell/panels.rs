use vde_core::{Edge, Rect};
use vde_protocol::server::vde_shell_surface_v1;
use vde_wm::Window;

use super::{
    Shell,
    parts::{Raw, ShellPart, Station, along},
    surface::SurfaceId,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hides {
    #[default]
    Never,
    WhenTouched,
    Always,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bearing {
    pub floats: i32,
    pub shades: i32,
    pub hides: Hides,
    pub stays: bool,
    pub is_crowded: bool,
    pub is_away: bool,
    pub comes_back: bool,
}

impl From<vde_shell_surface_v1::Hiding> for Hides {
    fn from(hiding: vde_shell_surface_v1::Hiding) -> Self {
        match hiding {
            vde_shell_surface_v1::Hiding::WhenTouched => Self::WhenTouched,
            vde_shell_surface_v1::Hiding::Always => Self::Always,
            _ => Self::Never,
        }
    }
}

impl Bearing {
    pub const fn takes_no_place(&self) -> bool {
        !matches!(self.hides, Hides::Never) || self.comes_back
    }

    const fn wants_to_be_away(&self) -> bool {
        match self.hides {
            Hides::Never => false,
            Hides::WhenTouched => self.is_crowded,
            Hides::Always => true,
        }
    }
}

impl Shell {
    pub(super) fn bears_itself(&mut self, id: SurfaceId, how: impl FnOnce(&mut Bearing)) {
        let moves = self.moving.is_on();

        let Some(part) = self
            .parts
            .iter_mut()
            .find(|part| part.surface == id && matches!(part.station, Station::Panel { .. }))
        else {
            return;
        };
        let before = part.bearing;

        how(&mut part.bearing);
        part.bearing.comes_back =
            part.bearing.hides == Hides::Never && (before.comes_back || before.is_away && moves);

        let now = part.bearing;

        if now == before {
            return;
        }

        if part.is_shown
            && (before.floats, before.shades, before.hides) != (now.floats, now.shades, now.hides)
        {
            self.settle_the_parts();
            self.tell_windows();
        }

        self.is_stale = true;
    }

    pub(super) fn is_as_thick_as(&mut self, id: SurfaceId, now: i32) {
        let Some(part) = self.parts.iter_mut().find(|part| part.surface == id) else {
            return;
        };
        let Station::Panel { thickness, .. } = &mut part.station else {
            return;
        };

        if std::mem::replace(thickness, now) != now && part.is_shown {
            self.settle_the_parts();
            self.tell_windows();
        }
    }

    pub(super) fn give_the_panels_their_place(&mut self) {
        let mut has_come_back = false;

        for part in &mut self.parts {
            let is_there = part.bearing.comes_back
                && !part.bearing.is_away
                && self.moving.has_arrived(part.surface, self.now);

            part.bearing.comes_back &= !is_there;
            has_come_back |= is_there;
        }

        if has_come_back {
            self.settle_the_parts();
            self.tell_windows();
        }
    }

    pub(super) fn look_at_the_panels(&mut self) {
        let seen: Vec<(usize, Bearing)> = self
            .parts
            .iter()
            .enumerate()
            .filter_map(|(at, part)| Some((at, self.bearing_now(part)?)))
            .collect();

        for (at, now) in seen {
            let part = &mut self.parts[at];
            let before = std::mem::replace(&mut part.bearing, now);

            if before.is_crowded != now.is_crowded
                && let Raw::Own(raw) = &part.raw
            {
                raw.crowded(u32::from(now.is_crowded));
            }

            self.is_stale |= before.is_away != now.is_away;
        }
    }

    fn bearing_now(&self, part: &ShellPart) -> Option<Bearing> {
        let Station::Panel { edge, thickness } = part.station else {
            return None;
        };
        let bearing = part.bearing;

        if !part.is_shown {
            return None;
        }

        let on = self
            .screens
            .iter()
            .find(|screen| screen.shown.name == part.screen)?;
        let screen = on.area;
        let reach = thickness.saturating_add(bearing.floats);
        let taken = along(self.free_for(part)?, edge, reach);
        let is_touched_by = |window: &Window| {
            self.screen_below(window.floating)
                .is_some_and(|on| on.shown.name == part.screen)
                && self.area_of_window(window).meets(&taken)
        };
        let crowded = Bearing {
            is_crowded: self.desktop.lowest_first().any(is_touched_by),
            ..bearing
        };
        let has_a_menu = self
            .popups
            .iter()
            .any(|popup| popup.is_shown && self.root_of(popup.surface) == part.surface);

        let is_held =
            bearing.stays || has_a_menu || self.is_pointed_at(edge, taken, screen, bearing);

        Some(Bearing {
            is_away: crowded.wants_to_be_away() && !is_held,
            ..crowded
        })
    }

    fn is_pointed_at(&self, edge: Edge, taken: Rect, screen: Rect, bearing: Bearing) -> bool {
        const BEYOND: i32 = 12;
        const NEAR: i32 = 2;

        let Some(at) = self
            .pointer()
            .map(|pointer| pointer.at)
            .filter(|at| screen.holds(*at))
        else {
            return false;
        };

        if bearing.is_away {
            let is_at_the_edge = match edge {
                Edge::Top => at.y < screen.origin.y + NEAR,
                Edge::Bottom => at.y >= screen.bottom() - NEAR,
                Edge::Left => at.x < screen.origin.x + NEAR,
                Edge::Right => at.x >= screen.right() - NEAR,
            };

            let carries_to_it = self.is_dragging() && self.window_carried().is_none();

            return is_at_the_edge && (!self.seat.is_pressed() || carries_to_it);
        }

        Rect::new(
            taken.origin.x - BEYOND,
            taken.origin.y - BEYOND,
            taken.size.width + 2 * BEYOND,
            taken.size.height + 2 * BEYOND,
        )
        .holds(at)
    }
}
