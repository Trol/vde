use std::time::Duration;

use vde_core::{Edge, Point, Rect, Size};
use vde_wm::{Window, WindowId, spread};

use super::{Placed, Shell, parts::Layer, screens::Screen, seat::LEFT, shifted};

const MIDDLE: u16 = 0x112;
const ESCAPE: u16 = 1;
const ENTER: u16 = 28;
const SPACE: u16 = 57;
const ARROWS: [(u16, Edge); 4] = [
    (105, Edge::Left),
    (106, Edge::Right),
    (103, Edge::Top),
    (108, Edge::Bottom),
];
const LASTS: Duration = Duration::from_millis(180);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    Desk,
    ShownDesk,
    Chosen,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plate {
    pub area: Rect,
    pub fill: Fill,
    pub opacity: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Laid {
    Picture(Box<Placed>),
    Plate(Plate),
}

#[derive(Debug)]
pub struct Overview {
    turned: Duration,
    is_closing: bool,
    was_moving: bool,
    chosen: Option<WindowId>,
    pressed: Option<Pressed>,
}

#[derive(Clone, Copy, Debug)]
struct Pressed {
    window: WindowId,
    from: Point,
    is_carried: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    window: WindowId,
    lies: Rect,
    goes: Rect,
}

impl Laid {
    pub(super) fn of(placed: Placed) -> Self {
        Self::Picture(Box::new(placed))
    }
}

impl Overview {
    fn opened_at(now: Duration) -> Self {
        Self {
            turned: now,
            is_closing: false,
            was_moving: true,
            chosen: None,
            pressed: None,
        }
    }

    const fn is_moving(&self, now: Duration) -> bool {
        now.saturating_sub(self.turned).as_nanos() < LASTS.as_nanos()
    }

    fn share(&self, now: Duration) -> f64 {
        let gone = now.saturating_sub(self.turned).as_secs_f64() / LASTS.as_secs_f64();
        let eased = 1.0 - (1.0 - gone.min(1.0)).powi(3);

        if self.is_closing { 1.0 - eased } else { eased }
    }

    fn turns_back(&mut self, now: Duration) {
        let gone = now.saturating_sub(self.turned).min(LASTS);

        self.turned = now.saturating_sub(LASTS - gone);
        self.is_closing = !self.is_closing;
        self.was_moving = true;
        self.pressed = None;
    }
}

impl Shell {
    pub fn show_all_windows_or_not(&mut self) {
        if self.is_seen_from_above() {
            self.leave_the_overview();
        } else if !self.is_locked() {
            self.open_the_overview();
        }
    }

    pub(super) fn open_the_overview(&mut self) {
        self.stop_switching(false);
        self.close_the_overlay();
        self.dismiss_menus();
        self.let_go_of_the_pointer();

        match &mut self.overview {
            Some(overview) if overview.is_closing => overview.turns_back(self.now),
            Some(_) => return,
            None => self.overview = Some(Overview::opened_at(self.now)),
        }

        self.is_stale = true;
        self.focus();
        self.look_below_the_pointer(0);
        self.point_from_above();
    }

    pub(super) fn leave_the_overview(&mut self) {
        let now = self.now;

        if let Some(overview) = self
            .overview
            .as_mut()
            .filter(|overview| !overview.is_closing)
        {
            overview.turns_back(now);
            self.is_stale = true;
            self.focus();
            self.look_below_the_pointer(0);
        }
    }

    pub(super) fn is_seen_from_above(&self) -> bool {
        self.overview
            .as_ref()
            .is_some_and(|overview| !overview.is_closing)
    }

    pub(super) fn move_the_overview(&mut self) {
        let Some(overview) = &mut self.overview else {
            return;
        };
        let is_moving = overview.is_moving(self.now);

        self.is_stale |= is_moving || overview.was_moving;
        overview.was_moving = is_moving;

        if overview.is_closing && !is_moving {
            self.overview = None;
        }
    }

    fn windows_on(&self, screen: &Screen) -> Vec<(&Window, Rect)> {
        self.desktop
            .lowest_first()
            .filter(|window| self.toplevels.contains_key(&window.id))
            .map(|window| (window, self.area_of_window(window)))
            .filter(|(window, _)| self.is_on(window, screen))
            .collect()
    }

    fn is_on(&self, window: &Window, screen: &Screen) -> bool {
        self.screen_below(window.floating)
            .is_some_and(|below| below.shown.name == screen.shown.name)
    }

    fn room_for_windows(&self, screen: &Screen) -> Rect {
        const AROUND: i32 = 48;

        let free = self.free_on(screen);
        let top = self
            .desks_from_above(screen)
            .first()
            .map_or(free.origin.y, |(_, area)| area.bottom());

        Rect::new(
            free.origin.x,
            top,
            free.size.width,
            free.bottom().saturating_sub(top),
        )
        .inset(AROUND)
    }

    fn desks_from_above(&self, screen: &Screen) -> Vec<(u32, Rect)> {
        const PART_OF_THE_SCREEN: i32 = 8;
        const FROM_THE_EDGE: i32 = 20;
        const BETWEEN: i32 = 16;

        let count = self.desktop.desks();

        if count < 2 {
            return Vec::new();
        }

        let free = self.free_on(screen);
        let whole = screen.area.size;
        let most = ((free.size.width - 2 * FROM_THE_EDGE - BETWEEN * (count as i32 - 1))
            / count as i32)
            .max(1);

        let width = (free.size.height / PART_OF_THE_SCREEN * whole.width / whole.height.max(1))
            .clamp(1, most);
        let height = (width * whole.height / whole.width.max(1)).max(1);
        let wide = width * count as i32 + BETWEEN * (count as i32 - 1);
        let left = free.origin.x + (free.size.width - wide) / 2;

        (0..count)
            .map(|desk| {
                let x = left + desk as i32 * (width + BETWEEN);

                (
                    desk,
                    Rect::new(x, free.origin.y + FROM_THE_EDGE, width, height),
                )
            })
            .collect()
    }

    fn spots_on(&self, screen: &Screen) -> Vec<Spot> {
        const BETWEEN: i32 = 28;

        let windows = self.windows_on(screen);
        let areas: Vec<Rect> = windows.iter().map(|(_, area)| *area).collect();
        let put = spread(&areas, self.room_for_windows(screen), BETWEEN);

        windows
            .into_iter()
            .zip(put)
            .map(|((window, lies), goes)| Spot {
                window: window.id,
                lies,
                goes: self.carried_from(window.id, goes),
            })
            .collect()
    }

    fn carried_from(&self, window: WindowId, goes: Rect) -> Rect {
        const MADE_SMALLER: i32 = 2;

        let carried = self
            .overview
            .as_ref()
            .and_then(|overview| overview.pressed)
            .filter(|pressed| pressed.is_carried && pressed.window == window);

        match (carried, self.pointer()) {
            (Some(_), Some(pointer)) => {
                let size = Size {
                    width: goes.size.width / MADE_SMALLER,
                    height: goes.size.height / MADE_SMALLER,
                };

                Rect {
                    origin: Point {
                        x: pointer.at.x.saturating_sub(size.width / 2),
                        y: pointer.at.y.saturating_sub(size.height / 2),
                    },
                    size,
                }
            }

            _ => goes,
        }
    }

    pub fn laid(&self, only: Option<WindowId>) -> Vec<Laid> {
        let Some(overview) = self
            .overview
            .as_ref()
            .filter(|_| only.is_none() && !self.is_locked())
        else {
            return if only.is_some() {
                self.placed_of(only).into_iter().map(Laid::of).collect()
            } else {
                self.laid_as_it_moves()
            };
        };
        let share = overview.share(self.now);
        let mut laid = Vec::new();

        self.lay_parts(&[Layer::Ground, Layer::Below], darkened(share), &mut laid);

        for screen in &self.screens {
            self.lay_the_desks(screen, share, &mut laid);
        }

        for screen in &self.screens {
            for spot in self.spots_on(screen) {
                self.lay_a_window(spot, overview.chosen == Some(spot.window), share, &mut laid);
            }
        }

        self.lay_parts(&[Layer::Edge, Layer::Corner, Layer::Above], 1.0, &mut laid);
        laid
    }

    fn lay_parts(&self, layers: &[Layer], opacity: f32, laid: &mut Vec<Laid>) {
        let mut placed = Vec::new();

        for layer in layers {
            self.place_parts(*layer, &mut placed);
        }

        laid.extend(placed.into_iter().map(|placed| {
            Laid::of(Placed {
                opacity: placed.opacity * opacity,
                ..placed
            })
        }));
    }

    fn lay_the_desks(&self, screen: &Screen, share: f64, laid: &mut Vec<Laid>) {
        for (desk, area) in self.desks_from_above(screen) {
            const RING: i32 = 3;

            laid.push(Laid::Plate(Plate {
                area: area.inset(-RING),
                fill: if desk == self.desktop.shown() {
                    Fill::ShownDesk
                } else {
                    Fill::Desk
                },
                opacity: share as f32,
            }));

            let within = |placed: Placed| {
                clipped(
                    Placed {
                        area: moved(placed.area, screen.area, area),
                        opacity: placed.opacity * share as f32,
                        ..placed
                    },
                    area,
                )
            };
            let mut ground = Vec::new();

            self.place_parts(Layer::Ground, &mut ground);
            laid.extend(ground.into_iter().filter_map(within).map(Laid::of));

            for window in self
                .desktop
                .on_the_desk(desk)
                .filter(|window| self.is_on(window, screen))
            {
                laid.extend(
                    self.pictures_of(window)
                        .into_iter()
                        .filter_map(within)
                        .map(Laid::of),
                );
            }
        }
    }

    fn lay_a_window(&self, spot: Spot, is_chosen: bool, share: f64, laid: &mut Vec<Laid>) {
        const RING: i32 = 4;

        let Some(window) = self.desktop.window(spot.window) else {
            return;
        };
        let now = between(spot.lies, spot.goes, share);

        if is_chosen {
            laid.push(Laid::Plate(Plate {
                area: now.inset(-RING),
                fill: Fill::Chosen,
                opacity: share as f32,
            }));
        }

        laid.extend(self.pictures_of(window).into_iter().map(|placed| {
            Laid::of(Placed {
                area: moved(placed.area, spot.lies, now),
                ..placed
            })
        }));
    }

    pub(super) fn pictures_of(&self, window: &Window) -> Vec<Placed> {
        let mut placed = Vec::new();

        if let Some(toplevel) = self.toplevels.get(&window.id) {
            let at = self.area_of_window(window).origin;

            self.place(
                toplevel.surface,
                shifted(at, toplevel.geometry),
                &mut placed,
            );
        }

        placed
    }

    fn window_from_above(&self, at: Point) -> Option<WindowId> {
        self.screens
            .iter()
            .flat_map(|screen| self.spots_on(screen))
            .rfind(|spot| spot.goes.holds(at))
            .map(|spot| spot.window)
    }

    fn desk_from_above(&self, at: Point) -> Option<u32> {
        self.screens
            .iter()
            .flat_map(|screen| self.desks_from_above(screen))
            .find(|(_, area)| area.holds(at))
            .map(|(desk, _)| desk)
    }

    pub(super) fn point_from_above(&mut self) {
        const CARRIED_AFTER: i32 = 8;

        let Some(at) = self.pointer().map(|pointer| pointer.at) else {
            return;
        };
        let below = self
            .window_from_above(at)
            .filter(|_| self.seat.pointed_at.is_none());
        let Some(overview) = &mut self.overview else {
            return;
        };

        if let Some(pressed) = &mut overview.pressed {
            let away = (at.x - pressed.from.x)
                .abs()
                .max((at.y - pressed.from.y).abs());

            pressed.is_carried |= away > CARRIED_AFTER;
            self.is_stale |= pressed.is_carried;
            return;
        }

        if below.is_some() && overview.chosen != below {
            overview.chosen = below;
            self.is_stale = true;
        }
    }

    pub(super) fn click_from_above(&mut self, code: u16, is_pressed: bool) {
        let Some(at) = self.pointer().map(|pointer| pointer.at) else {
            return;
        };
        let (window, desk) = (self.window_from_above(at), self.desk_from_above(at));
        let Some(overview) = &mut self.overview else {
            return;
        };

        match (code, is_pressed, overview.pressed.take()) {
            (LEFT, true, _) => {
                overview.pressed = window.map(|window| Pressed {
                    window,
                    from: at,
                    is_carried: false,
                });

                match desk {
                    Some(desk) if desk != self.desktop.shown() => self.go_to_the_desk(desk),
                    _ if window.is_none() => self.leave_the_overview(),
                    _ => {}
                }
            }

            (LEFT, false, Some(pressed)) if pressed.is_carried => {
                self.is_stale = true;

                if let Some(desk) = desk {
                    self.send_to_the_desk(pressed.window, Some(desk));
                }
            }

            (LEFT, false, Some(pressed)) => self.take_from_above(pressed.window),

            (MIDDLE, true, _) => {
                if let Some(window) = window {
                    self.ask_to_close(window);
                }
            }

            _ => {}
        }
    }

    fn take_from_above(&mut self, window: WindowId) {
        self.bring(window);
        self.leave_the_overview();
    }

    pub(super) fn type_from_above(&mut self, code: u16) {
        let chosen = self
            .overview
            .as_ref()
            .and_then(|overview| overview.chosen)
            .filter(|window| self.desktop.is_here(*window));

        match (code, chosen) {
            (ESCAPE, _) => self.leave_the_overview(),
            (ENTER | SPACE, Some(window)) => self.take_from_above(window),

            _ => {
                let toward = ARROWS.into_iter().find(|(arrow, _)| *arrow == code);

                if let Some((_, toward)) = toward {
                    self.choose_beside(chosen, toward);
                }
            }
        }
    }

    fn choose_beside(&mut self, chosen: Option<WindowId>, toward: Edge) {
        let spots: Vec<Spot> = self
            .screens
            .iter()
            .flat_map(|screen| self.spots_on(screen))
            .collect();
        let from = spots.iter().find(|spot| Some(spot.window) == chosen);
        let next = match from {
            None => spots.last(),

            Some(from) => spots
                .iter()
                .filter_map(|spot| Some((away_from(from.goes, spot.goes, toward)?, spot)))
                .min_by_key(|(away, _)| *away)
                .map(|(_, spot)| spot),
        };

        if let (Some(next), Some(overview)) = (next, &mut self.overview) {
            overview.chosen = Some(next.window);
            self.is_stale = true;
        }
    }
}

fn away_from(from: Rect, to: Rect, toward: Edge) -> Option<i64> {
    const ASIDE_COUNTS: i64 = 3;

    let middle = |area: Rect| {
        (
            i64::from(area.origin.x) * 2 + i64::from(area.size.width),
            i64::from(area.origin.y) * 2 + i64::from(area.size.height),
        )
    };
    let ((x, y), (to_x, to_y)) = (middle(from), middle(to));

    let (ahead, aside) = match toward {
        Edge::Left => (x - to_x, to_y - y),
        Edge::Right => (to_x - x, to_y - y),
        Edge::Top => (y - to_y, to_x - x),
        Edge::Bottom => (to_y - y, to_x - x),
    };

    (ahead > 0).then_some(ahead + aside.abs() * ASIDE_COUNTS)
}

fn darkened(share: f64) -> f32 {
    const LEFT_OVER: f64 = 0.4;

    (1.0 - share * (1.0 - LEFT_OVER)) as f32
}

pub(super) fn between(from: Rect, to: Rect, share: f64) -> Rect {
    let at = |from: i32, to: i32| {
        (f64::from(from) + (f64::from(to) - f64::from(from)) * share).round() as i32
    };

    Rect::new(
        at(from.origin.x, to.origin.x),
        at(from.origin.y, to.origin.y),
        at(from.size.width, to.size.width),
        at(from.size.height, to.size.height),
    )
}

pub(super) fn moved(area: Rect, from: Rect, to: Rect) -> Rect {
    let along = |at: i32, from: i32, length: i32, to: i32, long: i32| {
        let share = f64::from(at.saturating_sub(from)) / f64::from(length.max(1));

        (f64::from(to) + share * f64::from(long)).round() as i32
    };
    let across = |at| {
        along(
            at,
            from.origin.x,
            from.size.width,
            to.origin.x,
            to.size.width,
        )
    };
    let down = |at| {
        along(
            at,
            from.origin.y,
            from.size.height,
            to.origin.y,
            to.size.height,
        )
    };

    let (left, top) = (across(area.origin.x), down(area.origin.y));

    Rect::new(
        left,
        top,
        across(area.right()) - left,
        down(area.bottom()) - top,
    )
}

pub(super) fn clipped(placed: Placed, within: Rect) -> Option<Placed> {
    let area = placed.area;
    let left = area.origin.x.max(within.origin.x);
    let top = area.origin.y.max(within.origin.y);
    let right = area.right().min(within.right());
    let bottom = area.bottom().min(within.bottom());

    if left >= right || top >= bottom {
        return None;
    }

    let share = |at: i32, from: i32, length: i32| (at - from) as f32 / length as f32;
    let across = [
        share(left, area.origin.x, area.size.width),
        share(right, area.origin.x, area.size.width),
    ];
    let down = [
        share(top, area.origin.y, area.size.height),
        share(bottom, area.origin.y, area.size.height),
    ];

    Some(Placed {
        area: Rect::new(left, top, right - left, bottom - top),
        seen: placed.seen.cut(across, down),
        ..placed
    })
}

#[cfg(test)]
mod tests {
    use vde_core::{Edge, Rect};

    use super::{away_from, between, moved};

    #[test]
    fn what_lies_in_a_window_goes_with_it() {
        let (window, half) = (Rect::new(100, 100, 400, 200), Rect::new(0, 0, 200, 100));

        assert_eq!(moved(window, window, half), half);
        assert_eq!(
            moved(Rect::new(200, 150, 100, 100), window, half),
            Rect::new(50, 25, 50, 50)
        );
        assert_eq!(between(window, half, 0.0), window);
        assert_eq!(between(window, half, 1.0), half);
        assert_eq!(between(window, half, 0.5), Rect::new(50, 50, 300, 150));
    }

    #[test]
    fn an_arrow_goes_to_what_lies_that_way_and_nearest() {
        let from = Rect::new(0, 0, 100, 100);
        let (beside, further) = (Rect::new(120, 0, 100, 100), Rect::new(240, 0, 100, 100));

        assert!(away_from(from, beside, Edge::Right) < away_from(from, further, Edge::Right));
        assert_eq!(away_from(from, beside, Edge::Left), None);
        assert_eq!(away_from(from, beside, Edge::Top), None);
    }
}
