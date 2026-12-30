use vde_core::{Point, Rect, Size};

use crate::window::{Window, WindowId};

pub type Place<'a> = (&'a str, Rect);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Desktop {
    desks: u32,
    shown: u32,
    lowest_first: Vec<Window>,
    used_last: Vec<WindowId>,
    away: Vec<Away>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Away {
    window: WindowId,
    screen: String,
    place: Rect,
    origin: Point,
    put_at: Point,
}

impl Default for Desktop {
    fn default() -> Self {
        Self {
            desks: 1,
            shown: 0,
            lowest_first: Vec::new(),
            used_last: Vec::new(),
            away: Vec::new(),
        }
    }
}

impl Desktop {
    pub const fn desks(&self) -> u32 {
        self.desks
    }

    pub const fn shown(&self) -> u32 {
        self.shown
    }

    pub fn has_desks(&mut self, count: u32) {
        self.desks = count.max(1);
        self.shown = self.shown.min(self.desks - 1);

        for window in &mut self.lowest_first {
            window.desk = window.desk.map(|desk| desk.min(self.desks - 1));
        }
    }

    pub fn go_to(&mut self, desk: u32) -> bool {
        let is_another = desk < self.desks && desk != self.shown;

        if is_another {
            self.shown = desk;
        }

        is_another
    }

    pub const fn desk_beside(&self, is_backwards: bool) -> Option<u32> {
        if is_backwards {
            self.shown.checked_sub(1)
        } else if self.shown + 1 < self.desks {
            Some(self.shown + 1)
        } else {
            None
        }
    }

    pub fn desk_of(&self, id: WindowId) -> Option<u32> {
        self.window(self.head_of(id))?.desk
    }

    pub fn is_here(&self, id: WindowId) -> bool {
        self.desk_of(id).is_none_or(|desk| desk == self.shown)
    }

    pub fn send(&mut self, id: WindowId, desk: Option<u32>) {
        let head = self.head_of(id);

        if desk.is_none_or(|desk| desk < self.desks)
            && let Some(window) = self.window_mut(head)
        {
            window.desk = desk;
        }
    }

    pub fn open(&mut self, window: Window) {
        self.close(window.id);
        self.lowest_first.push(window);
        self.used_last.push(window.id);

        if window.parent.is_some() && self.is_here(window.id) {
            self.raise(window.id);
        } else {
            self.keep_the_families_together();
        }
    }

    pub fn place_over(&self, size: Size, parent: Rect, free: Rect) -> Rect {
        let within = |least: i32, most: i32, at: i32| at.min(most).max(least);
        let origin = Point {
            x: within(
                free.origin.x,
                free.right() - size.width,
                parent.origin.x + (parent.size.width - size.width) / 2,
            ),
            y: within(
                free.origin.y,
                free.bottom() - size.height,
                parent.origin.y + (parent.size.height - size.height) / 2,
            ),
        };

        Rect { origin, size }
    }

    pub fn place_for(&self, size: Size, free: Rect) -> Rect {
        const STEP: i32 = 32;

        let middle = |start: i32, whole: i32, length: i32| start + (whole - length).max(0) / 2;
        let mut origin = Point {
            x: middle(free.origin.x, free.size.width, size.width),
            y: middle(free.origin.y, free.size.height, size.height),
        };

        for _ in &self.lowest_first {
            let is_taken = self
                .lowest_first
                .iter()
                .any(|window| window.floating.origin == origin);

            if !is_taken {
                break;
            }

            origin.x += STEP;
            origin.y += STEP;
        }

        if !free.holds(origin) {
            origin = free.origin;
        }

        origin.x = origin.x.min(free.right() - size.width).max(free.origin.x);
        origin.y = origin.y.min(free.bottom() - size.height).max(free.origin.y);

        Rect { origin, size }
    }

    pub fn close(&mut self, id: WindowId) -> Option<Window> {
        let at = self.at(id)?;

        for window in &mut self.lowest_first {
            window.parent.take_if(|parent| *parent == id);
        }

        self.used_last.retain(|used| *used != id);

        Some(self.lowest_first.remove(at))
    }

    pub fn raise(&mut self, id: WindowId) {
        if self.at(id).is_none() {
            return;
        }

        if let Some(desk) = self.desk_of(id) {
            self.shown = desk;
        }

        let family: Vec<WindowId> = self.elders(id).collect();

        for id in family.into_iter().rev() {
            self.put_on_top(id, false);
        }

        let asks_first = self
            .used_last
            .iter()
            .rev()
            .copied()
            .find(|other| {
                self.window(*other)
                    .is_some_and(|window| window.is_modal && !window.is_minimized)
                    && self.elders(*other).skip(1).any(|elder| elder == id)
            })
            .unwrap_or(id);

        self.was_used(asks_first);
        self.keep_the_families_together();
    }

    pub fn arrange(&mut self, lowest_first: impl IntoIterator<Item = (WindowId, bool)>) {
        for (id, is_minimized) in lowest_first {
            if self.at(id).is_some() {
                self.put_on_top(id, is_minimized);
                self.was_used(id);
            }
        }

        self.keep_the_families_together();
    }

    pub fn belongs_to(&mut self, id: WindowId, parent: Option<WindowId>) {
        let is_its_own_elder =
            parent.is_some_and(|parent| self.elders(parent).any(|elder| elder == id));

        if !is_its_own_elder && let Some(window) = self.window_mut(id) {
            window.parent = parent;
            self.keep_the_families_together();
        }
    }

    pub fn stays_on_top(&mut self, id: WindowId, stays_on_top: bool) {
        let head = self.head_of(id);

        if let Some(window) = self.window_mut(head) {
            window.stays_on_top = stays_on_top;
            self.keep_the_families_together();
        }
    }

    pub fn head_of(&self, id: WindowId) -> WindowId {
        self.elders(id).last().unwrap_or(id)
    }

    fn elders(&self, id: WindowId) -> impl Iterator<Item = WindowId> {
        std::iter::successors(Some(id), |id| self.window(*id)?.parent)
    }

    fn put_on_top(&mut self, id: WindowId, is_minimized: bool) {
        if let Some(at) = self.at(id) {
            let window = self.lowest_first.remove(at);

            self.lowest_first.push(Window {
                is_minimized,
                ..window
            });
        }
    }

    fn was_used(&mut self, id: WindowId) {
        self.used_last.retain(|used| *used != id);
        self.used_last.push(id);
    }

    fn keep_the_families_together(&mut self) {
        let mut left = std::mem::take(&mut self.lowest_first);

        while !left.is_empty() {
            let is_waiting = |window: &Window| {
                window
                    .parent
                    .is_some_and(|parent| left.iter().any(|other| other.id == parent))
            };
            let first = left
                .iter()
                .position(|window| !is_waiting(window))
                .unwrap_or_default();
            let mut placed = vec![left.remove(first)];

            while let Some(window) = placed.pop() {
                let children: Vec<Window> = left
                    .extract_if(.., |child| child.parent == Some(window.id))
                    .collect();

                self.lowest_first.push(window);
                placed.extend(children.into_iter().rev());
            }
        }

        let (on_top, below): (Vec<Window>, Vec<Window>) =
            self.lowest_first.iter().partition(|window| {
                self.window(self.head_of(window.id))
                    .is_some_and(|head| head.stays_on_top)
            });

        self.lowest_first = [below, on_top].concat();
    }

    pub fn screens_changed(&mut self, before: &[Place<'_>], after: &[Place<'_>], free: Rect) {
        let windows = &self.lowest_first;

        self.away
            .retain(|away| windows.iter().any(|window| window.id == away.window));

        let named = |places: &[Place<'_>], name: &str| {
            places
                .iter()
                .find(|(known, _)| *known == name)
                .map(|(_, area)| *area)
        };

        for window in &mut self.lowest_first {
            let away = self
                .away
                .iter()
                .position(|away| (away.window, away.put_at) == (window.id, window.floating.origin));
            let comes_back = away.and_then(|at| {
                let away = &self.away[at];

                Some(shifted(
                    away.place,
                    away.origin,
                    named(after, &away.screen)?.origin,
                ))
            });

            if let Some(place) = comes_back {
                window.floating = place;
                self.away.retain(|away| away.window != window.id);
                continue;
            }

            let Some((name, area)) = before
                .iter()
                .find(|(_, area)| area.holds(middle_of(window.floating)))
            else {
                continue;
            };

            if let Some(now) = named(after, name) {
                window.floating = shifted(window.floating, area.origin, now.origin);

                if let Some(at) = away {
                    self.away[at].put_at = window.floating.origin;
                }
            } else {
                self.away.retain(|away| away.window != window.id);
                self.away.push(Away {
                    window: window.id,
                    screen: (*name).to_owned(),
                    place: window.floating,
                    origin: area.origin,
                    put_at: window.floating.origin,
                });
            }
        }

        let areas: Vec<Rect> = after.iter().map(|(_, area)| *area).collect();

        self.bring_within(&areas, free);
    }

    fn bring_within(&mut self, screens: &[Rect], free: Rect) {
        for Window { id, floating, .. } in &mut self.lowest_first {
            let Rect { origin, size } = *floating;
            let (last_x, last_y) = (floating.right() - 1, floating.bottom() - 1);

            let corners = [
                origin,
                Point {
                    x: last_x,
                    ..origin
                },
                Point {
                    y: last_y,
                    ..origin
                },
                Point {
                    x: last_x,
                    y: last_y,
                },
            ];
            let is_seen = corners
                .iter()
                .all(|corner| screens.iter().any(|screen| screen.holds(*corner)));

            if !is_seen && !free.is_empty() {
                floating.origin = Point {
                    x: origin.x.min(free.right() - size.width).max(free.origin.x),
                    y: origin.y.min(free.bottom() - size.height).max(free.origin.y),
                };

                for away in &mut self.away {
                    if (away.window, away.put_at) == (*id, origin) {
                        away.put_at = floating.origin;
                    }
                }
            }
        }
    }

    pub fn latest_first(&self) -> Vec<(WindowId, bool)> {
        let (minimized, shown): (Vec<&Window>, Vec<&Window>) = self
            .used_last
            .iter()
            .rev()
            .filter_map(|id| self.window(*id))
            .partition(|window| window.is_minimized);

        shown
            .into_iter()
            .chain(minimized)
            .map(|window| (window.id, window.is_minimized))
            .collect()
    }

    pub fn latest_first_here(&self) -> Vec<(WindowId, bool)> {
        let mut here = self.latest_first();

        here.retain(|(window, _)| self.is_here(*window));
        here
    }

    pub fn window_mut(&mut self, id: WindowId) -> Option<&mut Window> {
        let at = self.at(id)?;

        self.lowest_first.get_mut(at)
    }

    pub fn window(&self, id: WindowId) -> Option<&Window> {
        self.lowest_first.get(self.at(id)?)
    }

    pub fn focused(&self) -> Option<&Window> {
        self.used_last
            .iter()
            .rev()
            .filter_map(|id| self.window(*id))
            .find(|window| self.is_seen(window))
    }

    pub fn is_seen(&self, window: &Window) -> bool {
        self.is_here(window.id)
            && self
                .elders(window.id)
                .filter_map(|elder| self.window(elder))
                .all(|elder| !elder.is_minimized)
    }

    pub fn on_the_desk(&self, desk: u32) -> impl Iterator<Item = &Window> {
        self.lowest_first.iter().filter(move |window| {
            self.desk_of(window.id).is_none_or(|on| on == desk)
                && self
                    .elders(window.id)
                    .filter_map(|elder| self.window(elder))
                    .all(|elder| !elder.is_minimized)
        })
    }

    pub fn all_here(&self) -> impl Iterator<Item = &Window> {
        self.lowest_first
            .iter()
            .filter(|window| self.is_here(window.id))
    }

    pub fn lowest_first(&self) -> impl DoubleEndedIterator<Item = &Window> {
        self.lowest_first
            .iter()
            .filter(|window| self.is_seen(window))
    }

    fn at(&self, id: WindowId) -> Option<usize> {
        self.lowest_first.iter().position(|window| window.id == id)
    }
}

const fn middle_of(area: Rect) -> Point {
    Point {
        x: area.origin.x.saturating_add(area.size.width / 2),
        y: area.origin.y.saturating_add(area.size.height / 2),
    }
}

const fn shifted(place: Rect, from: Point, to: Point) -> Rect {
    Rect {
        origin: Point {
            x: place.origin.x.saturating_add(to.x.saturating_sub(from.x)),
            y: place.origin.y.saturating_add(to.y.saturating_sub(from.y)),
        },
        size: place.size,
    }
}

#[cfg(test)]
mod tests {
    use vde_core::{Rect, Size};

    use super::Desktop;
    use crate::window::{Window, WindowId};

    fn with_windows(ids: impl IntoIterator<Item = u64>) -> Desktop {
        let mut desktop = Desktop::default();

        for id in ids {
            desktop.open(Window {
                id: WindowId(id),
                floating: Rect::new(0, 0, 10, 10),
                ..Window::default()
            });
        }

        desktop
    }

    fn focused(desktop: &Desktop) -> Option<WindowId> {
        desktop.focused().map(|window| window.id)
    }

    #[test]
    fn closing_the_focused_window_focuses_the_one_used_before_it() {
        let mut desktop = with_windows([1, 2, 3]);

        desktop.raise(WindowId(1));

        assert_eq!(focused(&desktop), Some(WindowId(1)));

        desktop.close(WindowId(1));

        assert_eq!(focused(&desktop), Some(WindowId(3)));
    }

    fn seen(desktop: &Desktop) -> Vec<u64> {
        desktop.lowest_first().map(|window| window.id.0).collect()
    }

    #[test]
    fn a_child_stays_above_its_parent_and_the_parent_can_still_be_used() {
        let mut desktop = with_windows([1, 2, 3, 4]);

        desktop.belongs_to(WindowId(2), Some(WindowId(1)));
        desktop.belongs_to(WindowId(4), Some(WindowId(2)));
        desktop.belongs_to(WindowId(1), Some(WindowId(4)));

        assert_eq!(seen(&desktop), [1, 2, 4, 3]);

        desktop.raise(WindowId(1));

        assert_eq!(seen(&desktop), [3, 1, 2, 4]);
        assert_eq!(focused(&desktop), Some(WindowId(1)));

        desktop.raise(WindowId(3));
        desktop.raise(WindowId(4));

        assert_eq!(seen(&desktop), [3, 1, 2, 4]);
        assert_eq!(focused(&desktop), Some(WindowId(4)));
        assert_eq!(desktop.head_of(WindowId(4)), WindowId(1));

        desktop.window_mut(WindowId(1)).unwrap().is_minimized = true;

        assert_eq!(seen(&desktop), [3]);
        assert_eq!(focused(&desktop), Some(WindowId(3)));

        desktop.raise(WindowId(1));
        desktop.close(WindowId(1));
        desktop.raise(WindowId(3));

        assert_eq!(seen(&desktop), [2, 4, 3]);
    }

    #[test]
    fn a_window_that_stays_on_top_is_above_those_used_and_opened_after_it() {
        let mut desktop = with_windows([1, 2, 3]);

        desktop.belongs_to(WindowId(2), Some(WindowId(1)));
        desktop.stays_on_top(WindowId(2), true);
        desktop.raise(WindowId(3));

        assert_eq!(seen(&desktop), [3, 1, 2]);
        assert_eq!(focused(&desktop), Some(WindowId(3)));

        desktop.open(Window {
            id: WindowId(4),
            ..Window::default()
        });

        assert_eq!(seen(&desktop), [3, 4, 1, 2]);

        desktop.stays_on_top(WindowId(1), false);
        desktop.raise(WindowId(3));

        assert_eq!(seen(&desktop), [4, 1, 2, 3]);
    }

    #[test]
    fn a_child_that_has_to_be_answered_first_is_used_instead_of_its_parent() {
        let mut desktop = with_windows([1, 2, 3]);

        desktop.belongs_to(WindowId(2), Some(WindowId(1)));
        desktop.window_mut(WindowId(2)).unwrap().is_modal = true;
        desktop.raise(WindowId(1));

        assert_eq!(focused(&desktop), Some(WindowId(2)));
        assert_eq!(seen(&desktop), [3, 1, 2]);
    }

    #[test]
    fn a_child_opens_in_the_middle_of_its_parent_and_within_the_screen() {
        let desktop = Desktop::default();
        let free = Rect::new(0, 0, 1000, 700);
        let size = Size {
            width: 200,
            height: 100,
        };

        for (parent, x, y) in [
            (Rect::new(300, 200, 400, 300), 400, 300),
            (Rect::new(900, 650, 90, 40), 800, 600),
            (Rect::new(-300, -200, 300, 200), 0, 0),
        ] {
            assert_eq!(
                desktop.place_over(size, parent, free),
                Rect::new(x, y, 200, 100)
            );
        }
    }

    #[test]
    fn a_minimized_window_is_seen_and_focused_again_once_it_is_raised() {
        let mut desktop = with_windows([1, 2]);

        desktop.window_mut(WindowId(2)).unwrap().is_minimized = true;

        assert_eq!(seen(&desktop), [1]);
        assert_eq!(focused(&desktop), Some(WindowId(1)));

        desktop.raise(WindowId(2));

        assert_eq!(seen(&desktop), [1, 2]);
        assert_eq!(focused(&desktop), Some(WindowId(2)));
    }

    #[test]
    fn a_window_opens_in_the_middle_and_beside_one_that_is_there_already() {
        let free = Rect::new(100, 50, 110, 210);
        let size = Size {
            width: 10,
            height: 10,
        };
        let vast = Size {
            width: 500,
            height: 500,
        };
        let mut desktop = Desktop::default();

        for (id, left) in [(1, 150), (2, 182), (3, 100)] {
            let floating = desktop.place_for(size, free);

            assert_eq!(floating.origin.x, left);

            desktop.open(Window {
                id: WindowId(id),
                floating,
                ..Window::default()
            });
        }

        assert_eq!(Desktop::default().place_for(vast, free).origin, free.origin);
    }

    #[test]
    fn a_window_that_reaches_past_the_screens_is_brought_back_and_others_stay() {
        let screens = [Rect::new(0, 0, 1000, 800), Rect::new(1000, 0, 1000, 800)];
        let free = Rect::new(0, 32, 1000, 768);
        let mut desktop = Desktop::default();

        for (id, floating) in [
            (1, Rect::new(900, 100, 200, 100)),
            (2, Rect::new(1950, 700, 200, 200)),
            (3, Rect::new(-50, 0, 3000, 100)),
        ] {
            desktop.open(Window {
                id: WindowId(id),
                floating,
                ..Window::default()
            });
        }

        desktop.bring_within(&screens, free);

        let places: Vec<(i32, i32)> = desktop
            .lowest_first()
            .map(|window| (window.floating.origin.x, window.floating.origin.y))
            .collect();

        assert_eq!(places, [(900, 100), (800, 600), (0, 32)]);
    }

    #[test]
    fn a_window_that_is_gone_changes_nothing() {
        let mut desktop = with_windows([1, 2]);

        let before = desktop.clone();

        desktop.raise(WindowId(9));

        assert_eq!(desktop.close(WindowId(9)), None);
        assert_eq!(desktop, before);
    }

    #[test]
    fn a_window_comes_back_with_its_screen_unless_it_was_moved_meanwhile() {
        const LEFT: Rect = Rect::new(0, 0, 1000, 800);
        const RIGHT: Rect = Rect::new(1000, 0, 1000, 800);

        let both = [("DP-1", LEFT), ("DP-2", RIGHT)];
        let at = |desktop: &Desktop, id: u64| {
            let origin = desktop.window(WindowId(id)).unwrap().floating.origin;

            (origin.x, origin.y)
        };
        let mut desktop = Desktop::default();

        for (id, x) in [(1, 100), (2, 1100), (3, 1500)] {
            desktop.open(Window {
                id: WindowId(id),
                floating: Rect::new(x, 50, 300, 200),
                ..Window::default()
            });
        }

        desktop.screens_changed(&both, &both[..1], LEFT);

        assert_eq!(
            [1, 2, 3].map(|id| at(&desktop, id)),
            [(100, 50), (700, 50), (700, 50)]
        );

        desktop.window_mut(WindowId(3)).unwrap().floating.origin.x = 20;
        desktop.screens_changed(&both[..1], &both, LEFT);

        assert_eq!(
            [1, 2, 3].map(|id| at(&desktop, id)),
            [(100, 50), (1100, 50), (20, 50)]
        );

        desktop.screens_changed(&both, &[("DP-2", LEFT)], LEFT);

        assert_eq!([1, 2].map(|id| at(&desktop, id)), [(100, 50), (100, 50)]);

        desktop.screens_changed(&[("DP-2", LEFT)], &both, LEFT);

        assert_eq!([1, 2].map(|id| at(&desktop, id)), [(100, 50), (1100, 50)]);
    }

    #[test]
    fn a_window_is_seen_on_its_own_desk_and_brought_up_there() {
        let mut desktop = with_windows([1, 2, 3]);

        desktop.has_desks(3);
        desktop.send(WindowId(1), Some(0));
        desktop.send(WindowId(2), Some(1));

        assert_eq!(seen(&desktop), [1, 3]);

        assert!(desktop.go_to(1));
        assert_eq!(seen(&desktop), [2, 3]);
        assert!(!desktop.go_to(1) && !desktop.go_to(3));

        desktop.raise(WindowId(1));

        assert_eq!((desktop.shown(), focused(&desktop)), (0, Some(WindowId(1))));
        assert_eq!(desktop.desk_beside(true), None);
        assert_eq!(desktop.desk_beside(false), Some(1));

        desktop.go_to(1);
        desktop.has_desks(1);

        assert_eq!(seen(&desktop).len(), 3);
    }

    #[test]
    fn a_child_is_where_its_parent_is_and_does_not_take_the_person_there() {
        let mut desktop = with_windows([1, 2]);

        desktop.has_desks(2);
        desktop.send(WindowId(1), Some(1));
        desktop.send(WindowId(2), Some(0));
        desktop.open(Window {
            id: WindowId(3),
            parent: Some(WindowId(1)),
            desk: Some(0),
            ..Window::default()
        });

        assert_eq!((desktop.shown(), seen(&desktop)), (0, vec![2]));

        desktop.send(WindowId(3), Some(0));

        assert_eq!(seen(&desktop).len(), 3);
    }
}
