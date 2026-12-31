use std::time::Duration;

use vde_config::{Corners, InACorner};
use vde_core::Rect;
use vde_wm::Placement;

use super::Shell;

#[derive(Clone, Copy, Debug)]
struct Rest {
    at: (f64, f64),
    does: InACorner,
    since: Duration,
    is_done: bool,
}

#[derive(Debug, Default)]
pub struct AtTheCorners {
    wished: Corners,
    rest: Option<Rest>,
}

impl Shell {
    pub fn has_corners_that_do(&mut self, wished: Corners) {
        if self.corners.wished != wished {
            self.corners = AtTheCorners { wished, rest: None };
        }
    }

    pub(super) fn look_at_the_corners(&mut self) {
        const LEFT_BEHIND: f64 = 24.0;

        if self.corners.wished == Corners::default() {
            return;
        }

        let Some(place) = self.seat.place() else {
            return;
        };

        let found = self.corner_at(place);
        let is_still_near = self.corners.rest.is_some_and(|rest| {
            rest.is_done && (rest.at.0 - place.0).hypot(rest.at.1 - place.1) < LEFT_BEHIND
        });

        if is_still_near || found.is_some() && self.corners.rest.is_some() {
            return;
        }

        self.corners.rest = found.map(|does| Rest {
            at: place,
            does,
            since: self.now,
            is_done: false,
        });
    }

    pub(super) fn does_what_the_corner_does_at(&self) -> Option<Duration> {
        const RESTS_FOR: Duration = Duration::from_millis(150);

        self.corners
            .rest
            .filter(|rest| !rest.is_done)
            .map(|rest| rest.since + RESTS_FOR)
    }

    pub(super) fn do_what_the_corner_does(&mut self) {
        if self
            .does_what_the_corner_does_at()
            .is_none_or(|due| self.now < due)
        {
            return;
        }

        let may_act = self.may_a_corner_act();
        let Some(rest) = &mut self.corners.rest else {
            return;
        };

        rest.is_done = true;

        match rest.does {
            _ if !may_act => {}
            InACorner::Nothing => {}
            InACorner::AllWindows => self.show_all_windows_or_not(),
            InACorner::TheDesktop => self.show_the_desk_or_the_windows(),
            InACorner::StartMenu => self.open_the_launcher(),
            InACorner::Lock => self.ask_to_lock(),
        }
    }

    fn may_a_corner_act(&self) -> bool {
        let is_filled = || {
            self.window_below_the_pointer()
                .and_then(|window| self.desktop.window(window))
                .is_some_and(|window| window.placement == Placement::Fullscreen)
        };

        !self.seat.is_pressed()
            && self.seat.grab.is_none()
            && !self.is_dragging()
            && !self.is_asleep()
            && !self.is_locked()
            && !self.is_the_pointer_held()
            && self.switching.is_none()
            && !is_filled()
    }

    fn corner_at(&self, place: (f64, f64)) -> Option<InACorner> {
        let areas: Vec<Rect> = self.screens.iter().map(|screen| screen.area).collect();
        let (is_right, is_low) = corner_of(&areas, place)?;

        let does = self.corners.wished.at(is_right, is_low);

        (does != InACorner::Nothing).then_some(does)
    }
}

fn corner_of(screens: &[Rect], (x, y): (f64, f64)) -> Option<(bool, bool)> {
    const NEAR: f64 = 1.0;

    let holds = |area: &Rect, x: f64, y: f64| {
        (f64::from(area.origin.x)..f64::from(area.right())).contains(&x)
            && (f64::from(area.origin.y)..f64::from(area.bottom())).contains(&y)
    };
    let area = screens.iter().find(|area| holds(area, x, y))?;
    let side = |place: f64, start: i32, end: i32| {
        if place < f64::from(start) + NEAR {
            Some(false)
        } else if place >= f64::from(end) - NEAR {
            Some(true)
        } else {
            None
        }
    };

    let is_right = side(x, area.origin.x, area.right())?;
    let is_low = side(y, area.origin.y, area.bottom())?;
    let beyond = |is_after: bool, start: i32, end: i32| {
        if is_after {
            f64::from(end)
        } else {
            f64::from(start) - NEAR
        }
    };

    let beside = beyond(is_right, area.origin.x, area.right());
    let above_or_below = beyond(is_low, area.origin.y, area.bottom());

    let goes_on = screens
        .iter()
        .any(|other| holds(other, beside, y) || holds(other, x, above_or_below));

    (!goes_on).then_some((is_right, is_low))
}

#[cfg(test)]
mod tests {
    use vde_core::Rect;

    use super::corner_of;

    #[test]
    fn a_corner_is_where_the_pointer_can_go_no_further_either_way() {
        let screens = [Rect::new(0, 0, 1000, 800), Rect::new(1000, 0, 1000, 600)];
        let of = |x, y| corner_of(&screens, (x, y));

        assert_eq!(of(0.0, 0.0), Some((false, false)));
        assert_eq!(of(0.4, 799.6), Some((false, true)));
        assert_eq!(of(999.5, 799.5), Some((true, true)));
        assert_eq!(of(1999.0, 599.0), Some((true, true)));
        assert_eq!(of(999.5, 0.0), None);
        assert_eq!(of(1000.0, 599.5), None);
        assert_eq!(of(0.0, 400.0), None);
        assert_eq!(of(5.0, 0.0), None);
        assert_eq!(of(3000.0, 0.0), None);
    }
}
