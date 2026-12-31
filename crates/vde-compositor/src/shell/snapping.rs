use vde_core::{Edge, Point, Rect};
use vde_wm::{Placement, Step, Tile, WindowId};

use super::{
    Fill, Laid, Plate, Shell,
    screens::Screen,
    springs::{Course, Look, Moves, Start},
    styles::{self, Landed},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landing {
    screen: String,
    placement: Placement,
    pub(super) area: Rect,
}

#[derive(Clone, Copy, Debug)]
pub struct Indicator {
    course: Course,
    to: Look,
}

impl Shell {
    pub fn step_the_focused(&mut self, toward: Edge) {
        let Some(window) = self.head_that_is_used() else {
            return;
        };
        let Some(known) = self.desktop.window(window).copied() else {
            return;
        };

        match known.placement.stepped(toward) {
            Step::Stay => {}
            Step::Minimize => self.minimize(window),

            Step::Put(placement) => {
                let screen = self.screen_below(known.floating).map(name_of);

                self.put_there(window, screen, placement);
            }

            Step::PutBeyond(placement) => {
                if let Some(screen) = self.screen_beyond(known.floating, toward).map(name_of) {
                    self.put_there(window, Some(screen), placement);
                }
            }
        }
    }

    pub fn send_the_focused(&mut self, toward: Edge) {
        let Some(window) = self.head_that_is_used() else {
            return;
        };
        let Some(known) = self.desktop.window(window).copied() else {
            return;
        };

        if let Some(screen) = self.screen_beyond(known.floating, toward).map(name_of) {
            self.put_there(window, Some(screen), known.placement);
        }
    }

    pub(super) fn tile(&mut self, window: WindowId, tile: Tile) {
        let screen = self
            .desktop
            .window(window)
            .and_then(|known| self.screen_below(known.floating))
            .map(name_of);

        self.put_there(window, screen, Placement::Tiled(tile));
        self.bring(window);
    }

    pub(super) fn move_to(&mut self, window: WindowId, screen: String) {
        if let Some(placement) = self.desktop.window(window).map(|known| known.placement) {
            self.put_there(window, Some(screen), placement);
            self.bring(window);
        }
    }

    pub(super) fn is_the_landing_moving(&self) -> bool {
        self.indicator
            .is_some_and(|indicator| !indicator.course.is_over(self.now))
    }

    pub(super) fn forget_the_landing_once_unseen(&mut self) {
        let now = self.now;

        self.indicator
            .take_if(|indicator| indicator.course.is_over(now) && indicator.to.opacity <= 0.0);
    }

    pub(super) fn landing_as_it_is_seen(&self) -> Option<Laid> {
        let indicator = self.indicator?;
        let look = indicator.course.look(indicator.to, self.now);

        Some(Laid::Plate(Plate {
            area: look.area,
            fill: Fill::Landing,
            opacity: look.opacity,
        }))
    }

    fn indicate(&mut self, from: Look, to: Look, moves: &Moves) {
        let start = self.indicator.map_or_else(
            || Start::from(from),
            |indicator| indicator.course.turned(indicator.to, self.now),
        );

        self.indicator = Some(Indicator {
            course: Course::begun(start, to, moves, (self.now, self.moving.wished().pace())),
            to,
        });
        self.is_stale = true;
    }

    pub(super) fn stop_indicating(&mut self, landed: Landed) {
        if let Some(indicator) = self.indicator {
            let to = indicator.to.unseen();

            self.indicate(
                to,
                to,
                &styles::stops_indicating(&self.moving.wished(), landed),
            );
        }
    }

    pub(super) fn look_where_it_lands(&mut self, window: WindowId, at: Point) {
        let landing = self.screen_in_use().and_then(|screen| {
            let placement = Placement::beside(at, screen.area)?;
            let (_, split) = self.split_with(window, placement, screen);

            let area = placement.area(screen.area, self.free_on(screen), split)?;

            self.fits(window, area).then(|| Landing {
                screen: name_of(screen),
                placement,
                area,
            })
        });

        if landing == self.landing {
            return;
        }

        let lies = self
            .desktop
            .window(window)
            .map(|known| self.area_of_window(known))
            .unwrap_or_default();

        let wished = self.moving.wished();
        let before = |landing: Rect| {
            let screen = self
                .screen_below(landing)
                .map_or(landing, |screen| screen.area);

            styles::before_it_is_indicated(wished.style, lies, landing, screen)
        };

        match (&landing, &self.landing) {
            (Some(landing), _) => self.indicate(
                before(landing.area),
                Look::whole(landing.area),
                &styles::indicates(&wished),
            ),

            (None, Some(left)) => {
                let away = before(left.area);

                self.indicate(
                    away,
                    away.unseen(),
                    &styles::stops_indicating(&wished, Landed::Elsewhere),
                );
            }

            (None, None) => {}
        }

        self.landing = landing;
    }

    pub(super) fn land(&mut self, window: WindowId, from: Point) {
        let Some(Landing {
            screen, placement, ..
        }) = self.landing.take()
        else {
            return;
        };

        self.stop_indicating(Landed::There);

        if let Some(known) = self.desktop.window(window).copied() {
            self.desktop.lies_at(
                window,
                Rect {
                    origin: from,
                    ..known.floating
                },
            );
        }

        self.put_there(window, Some(screen), placement);
    }

    pub(super) fn put_there(
        &mut self,
        window: WindowId,
        screen: Option<String>,
        placement: Placement,
    ) {
        let Some(screen) =
            screen.and_then(|name| self.screens.iter().find(|known| known.shown.name == name))
        else {
            return;
        };

        let (home, free, name) = (screen.area, self.free_on(screen), screen.shown.name.clone());
        let (desk, split) = self.split_with(window, placement, screen);

        let fits = placement
            .area(home, free, split)
            .is_none_or(|area| self.fits(window, area));
        let Some(known) = self.desktop.window(window).copied().filter(|_| fits) else {
            return;
        };
        let is_there = self
            .screen_below(known.floating)
            .is_some_and(|screen| screen.area == home);

        if !is_there {
            let place = self.desktop.place_for(known.floating.size, free);

            self.desktop.lies_at(window, place);
            self.is_stale = true;
        }

        if matches!(placement, Placement::Tiled(_)) {
            self.desktop.is_split(&name, desk, split);
        }

        self.put(window, placement);
    }

    fn fits(&self, window: WindowId, area: Rect) -> bool {
        self.toplevels
            .get(&window)
            .is_some_and(|toplevel| toplevel.bounded(area.size) == area.size)
    }

    fn head_that_is_used(&self) -> Option<WindowId> {
        self.desktop
            .focused()
            .map(|window| self.desktop.head_of(window.id))
    }

    fn screen_beyond(&self, floating: Rect, toward: Edge) -> Option<&Screen> {
        let here = self.screen_below(floating)?.area;
        let away = |area: Rect| match toward {
            Edge::Left => here.origin.x - area.right(),
            Edge::Right => area.origin.x - here.right(),
            Edge::Top => here.origin.y - area.bottom(),
            Edge::Bottom => area.origin.y - here.bottom(),
        };
        let aside = |area: Rect| match toward {
            Edge::Left | Edge::Right => (here.origin.y - area.origin.y).abs(),
            Edge::Top | Edge::Bottom => (here.origin.x - area.origin.x).abs(),
        };

        self.screens
            .iter()
            .filter(|screen| away(screen.area) >= 0)
            .min_by_key(|screen| (away(screen.area), aside(screen.area)))
    }
}

fn name_of(screen: &Screen) -> String {
    screen.shown.name.clone()
}
