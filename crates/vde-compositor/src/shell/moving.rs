use std::{
    collections::{HashMap, HashSet},
    mem,
    ops::Range,
    time::Duration,
};

use vde_config::{Comes, Corner, Crosses, Motion};
use vde_core::{Edge, Point, Rect, Size};
use vde_wm::{Placement, Window, WindowId};

use super::{
    Placed, Shell,
    filling::Stale,
    overview::{Laid, between, clipped},
    surface::SurfaceId,
};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Who {
    Window(WindowId),
    Of(SurfaceId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Window {
        placement: Placement,
        is_led_by_hand: bool,
        has_a_desk: bool,
    },
    Menu,
    At(Edge),
    Ground,
    Lock,
    Carried,
}

#[derive(Clone, Debug)]
struct Actor {
    who: Who,
    kind: Kind,
    lies: Rect,
    goes: Rect,
    screen: Rect,
    pieces: Range<usize>,
}

#[derive(Debug, Default)]
pub struct Cast {
    actors: Vec<Actor>,
    pub placed: Vec<Placed>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    area: Rect,
    opacity: f32,
}

#[derive(Clone, Copy, Debug)]
enum Way {
    Grows,
    Rises,
    Fades,
    From(Point),
    Into(Rect),
}

#[derive(Clone, Copy, Debug)]
enum Cause {
    Itself,
    AnotherDesk { is_backwards: bool },
    PutAway,
}

#[derive(Clone, Copy, Debug)]
struct Course {
    from: Look,
    began: Duration,
    lasts: Duration,
    within: Option<Rect>,
}

#[derive(Debug)]
struct Gone {
    actor: Actor,
    placed: Vec<Placed>,
    course: Course,
    to: Look,
    above: Option<Who>,
}

#[derive(Debug, Default)]
pub struct Moving {
    wished: Option<Motion>,
    cast: Cast,
    desk: u32,
    screens: Vec<Rect>,
    put_away: HashSet<WindowId>,
    courses: HashMap<Who, Course>,
    gone: Vec<Gone>,
    was_moving: bool,
    was_locked: bool,
}

struct Stage<'a> {
    now: Duration,
    desk: u32,
    put_away: &'a HashSet<WindowId>,
    elsewhere: &'a HashSet<WindowId>,
}

impl Kind {
    pub const fn in_the(corner: Corner) -> Self {
        Self::At(match corner {
            Corner::TopLeft | Corner::BottomLeft => Edge::Left,
            Corner::TopRight | Corner::BottomRight => Edge::Right,
            Corner::Top => Edge::Top,
            Corner::Bottom => Edge::Bottom,
        })
    }

    const fn is_led_by_hand(self) -> bool {
        matches!(
            self,
            Self::Window {
                is_led_by_hand: true,
                ..
            }
        )
    }

    const fn has_a_desk(self) -> bool {
        matches!(
            self,
            Self::Window {
                has_a_desk: true,
                ..
            }
        )
    }
}

impl Actor {
    const fn at_rest(&self) -> Look {
        Look {
            area: self.goes,
            opacity: 1.0,
        }
    }

    fn moves_by_itself(&self, before: &Self) -> bool {
        let (
            Kind::Window { placement, .. },
            Kind::Window {
                placement: former, ..
            },
        ) = (self.kind, before.kind)
        else {
            return false;
        };
        let is_led = self.kind.is_led_by_hand() || before.kind.is_led_by_hand();

        let is_put = placement != former
            || placement != Placement::Floating
            || self.goes.size == before.goes.size;

        self.goes != before.goes && is_put && !is_led
    }

    fn aside(&self, way: Way) -> Look {
        const SMALLER: i32 = 18;
        const LOWER: i32 = 28;

        let Rect { origin, size } = self.goes;

        let (area, opacity) = match way {
            Way::Grows => {
                let (across, down) = (size.width / SMALLER, size.height / SMALLER);

                (
                    Rect::new(
                        origin.x + across / 2,
                        origin.y + down / 2,
                        size.width - across,
                        size.height - down,
                    ),
                    0.0,
                )
            }

            Way::Rises => (
                Rect::new(origin.x, origin.y + LOWER, size.width, size.height),
                0.0,
            ),
            Way::Fades => (self.goes, 0.0),
            Way::Into(area) => (area, 0.0),

            Way::From(by) => (
                Rect::new(origin.x + by.x, origin.y + by.y, size.width, size.height),
                1.0,
            ),
        };

        Look { area, opacity }
    }
}

impl Cast {
    pub fn enters(
        &mut self,
        (who, kind): (Who, Kind),
        (lies, goes): (Rect, Rect),
        screen: Rect,
        placed: impl FnOnce(&mut Vec<Placed>),
    ) {
        let first = self.placed.len();

        placed(&mut self.placed);

        if self.placed.len() > first {
            self.actors.push(Actor {
                who,
                kind,
                lies,
                goes,
                screen,
                pieces: first..self.placed.len(),
            });
        }
    }

    fn of(&self, who: Who) -> Option<&Actor> {
        self.actors.iter().find(|actor| actor.who == who)
    }

    fn holds(&self, surface: SurfaceId) -> bool {
        self.placed.iter().any(|placed| placed.surface == surface)
    }
}

impl Look {
    fn toward(self, to: Self, share: f64) -> Self {
        Self {
            area: between(self.area, to.area, share),
            opacity: (f64::from(self.opacity)
                + f64::from(to.opacity - self.opacity) * share.min(1.0))
                as f32,
        }
    }
}

impl Course {
    const fn is_over(&self, now: Duration) -> bool {
        now.saturating_sub(self.began).as_nanos() >= self.lasts.as_nanos()
    }

    fn look(&self, to: Look, now: Duration) -> Look {
        if self.is_over(now) {
            return to;
        }

        let gone = now.saturating_sub(self.began).as_secs_f64() / self.lasts.as_secs_f64();
        let eased = 1.0 - (1.0 - gone.min(1.0)).powi(3);

        self.from.toward(to, eased)
    }
}

impl Moving {
    pub const fn is_as(&mut self, wished: Motion) {
        self.wished = Some(wished);
    }

    pub fn lasts(&self, millis: u32) -> Duration {
        self.wished.unwrap_or_default().lasts(millis)
    }

    pub fn still_shows(&self, surface: SurfaceId) -> bool {
        self.cast.holds(surface)
            || self
                .gone
                .iter()
                .any(|gone| gone.placed.iter().any(|placed| placed.surface == surface))
    }

    fn is_on(&self, screen: Rect, now: Duration) -> bool {
        let of_the_gone = self
            .gone
            .iter()
            .any(|gone| gone.actor.screen == screen && !gone.course.is_over(now));

        of_the_gone
            || self.cast.actors.iter().any(|actor| {
                actor.screen == screen
                    && self
                        .courses
                        .get(&actor.who)
                        .is_some_and(|course| !course.is_over(now))
            })
    }

    fn is_going_on(&self, now: Duration) -> bool {
        let courses = self.gone.iter().map(|gone| &gone.course);

        self.courses
            .values()
            .chain(courses)
            .any(|course| !course.is_over(now))
    }

    fn comes_to_rest(&mut self) {
        self.courses.clear();
        self.gone.clear();
    }

    fn look_of(&self, actor: &Actor, now: Duration) -> Look {
        self.courses.get(&actor.who).map_or_else(
            || actor.at_rest(),
            |course| course.look(actor.at_rest(), now),
        )
    }

    fn way(&self, wished: &Motion, actor: &Actor, cause: Cause) -> Option<(Way, Duration)> {
        const OF_THE_GROUND: u32 = 400;

        let comes = |comes: Comes| match comes {
            Comes::Growing => Some(Way::Grows),
            Comes::Rising => Some(Way::Rises),
            Comes::Fading => Some(Way::Fades),
            Comes::AtOnce => None,
        };
        let crosses = |crosses: Crosses, by: Point| match crosses {
            Crosses::Sliding => Some(Way::From(by)),
            Crosses::Fading => Some(Way::Fades),
            Crosses::AtOnce => None,
        };
        let Size { width, height } = actor.goes.size;

        let (way, lasts) = match (actor.kind, cause) {
            (Kind::Window { .. }, Cause::AnotherDesk { is_backwards }) => {
                let wide = actor.screen.size.width;
                let by = Point {
                    x: if is_backwards { -wide } else { wide },
                    y: 0,
                };

                (crosses(wished.desktops, by), wished.desktops_last)
            }

            (Kind::Window { .. }, Cause::PutAway) => (
                comes(wished.windows).map(|_| Way::Into(self.in_the_panel(actor))),
                wished.windows_last,
            ),

            (Kind::Window { .. }, Cause::Itself) => (comes(wished.windows), wished.windows_last),
            (Kind::Menu, _) => (comes(wished.menus), wished.menus_last),

            (Kind::At(edge), _) => {
                let by = match edge {
                    Edge::Left => Point { x: -width, y: 0 },
                    Edge::Right => Point { x: width, y: 0 },
                    Edge::Top => Point { x: 0, y: -height },
                    Edge::Bottom => Point { x: 0, y: height },
                };

                (crosses(wished.notices, by), wished.notices_last)
            }

            (Kind::Ground, _) => (Some(Way::Fades), OF_THE_GROUND),
            (Kind::Lock, _) => (Some(Way::Fades), wished.windows_last),
            (Kind::Carried, _) => (None, 0),
        };
        let lasts = wished.lasts(lasts);

        way.filter(|_| lasts > Duration::ZERO)
            .map(|way| (way, lasts))
    }

    fn in_the_panel(&self, actor: &Actor) -> Rect {
        const SMALLER: i32 = 6;

        let panel = self
            .cast
            .actors
            .iter()
            .find(|other| {
                matches!(other.kind, Kind::At(_))
                    && matches!(other.who, Who::Of(_))
                    && other.screen == actor.screen
                    && (other.goes.size.width == actor.screen.size.width
                        || other.goes.size.height == actor.screen.size.height)
            })
            .map_or_else(
                || {
                    Rect::new(
                        actor.screen.origin.x,
                        actor.screen.bottom(),
                        actor.screen.size.width,
                        0,
                    )
                },
                |panel| panel.goes,
            );
        let (width, height) = (
            actor.goes.size.width / SMALLER,
            actor.goes.size.height / SMALLER,
        );
        let middle = |start: i32, long: i32| start + long / 2;
        let is_flat = panel.size.width >= panel.size.height;

        let (x, y) = if is_flat {
            (
                middle(actor.goes.origin.x, actor.goes.size.width),
                middle(panel.origin.y, panel.size.height),
            )
        } else {
            (
                middle(panel.origin.x, panel.size.width),
                middle(actor.goes.origin.y, actor.goes.size.height),
            )
        };

        Rect::new(x - width / 2, y - height / 2, width, height)
    }

    fn follow(&mut self, wished: &Motion, cast: &Cast, stage: &Stage<'_>) {
        const HEAD_START: Duration = Duration::from_millis(6);

        let began = stage.now.saturating_sub(HEAD_START);
        let turned = (stage.desk != self.desk).then_some(stage.desk < self.desk);

        for actor in &cast.actors {
            let within = turned
                .filter(|_| actor.kind.has_a_desk())
                .map(|_| actor.screen);

            if let Some(before) = self.cast.of(actor.who) {
                let lasts = wished.lasts(wished.sizes_last);

                if actor.kind.is_led_by_hand() {
                    self.courses.remove(&actor.who);
                } else if wished.sizes_move
                    && lasts > Duration::ZERO
                    && actor.moves_by_itself(before)
                {
                    self.courses.insert(
                        actor.who,
                        Course {
                            from: self.look_of(before, stage.now),
                            began,
                            lasts,
                            within: None,
                        },
                    );
                }

                continue;
            }

            let was_put_away = match actor.who {
                Who::Window(window) => self.put_away.remove(&window),
                Who::Of(_) => false,
            };
            let cause = match turned.filter(|_| actor.kind.has_a_desk()) {
                Some(is_backwards) => Cause::AnotherDesk { is_backwards },
                None if was_put_away => Cause::PutAway,
                None => Cause::Itself,
            };
            let leaving = self
                .gone
                .iter()
                .position(|gone| gone.actor.who == actor.who)
                .map(|at| self.gone.remove(at));

            if actor.kind == Kind::Lock {
                continue;
            }

            if let Some((way, lasts)) = self.way(wished, actor, cause) {
                let from = leaving.map_or_else(
                    || actor.aside(way),
                    |gone| gone.course.look(gone.to, stage.now),
                );

                self.courses.insert(
                    actor.who,
                    Course {
                        from,
                        began,
                        lasts,
                        within,
                    },
                );
            }
        }

        let mut above = None;
        let mut gone = Vec::new();

        for actor in &self.cast.actors {
            if cast.of(actor.who).is_some() {
                above = Some(actor.who);
                continue;
            }

            let cause = match actor.who {
                Who::Window(window) if stage.put_away.contains(&window) => Cause::PutAway,

                Who::Window(window) if stage.elsewhere.contains(&window) => match turned {
                    Some(is_backwards) => Cause::AnotherDesk {
                        is_backwards: !is_backwards,
                    },
                    None => Cause::Itself,
                },

                _ => Cause::Itself,
            };

            if actor.kind == Kind::Ground || actor.kind.is_led_by_hand() {
                continue;
            }

            if let Some((way, lasts)) = self.way(wished, actor, cause) {
                let within = matches!(cause, Cause::AnotherDesk { .. }).then_some(actor.screen);

                gone.push(Gone {
                    placed: self.cast.placed[actor.pieces.clone()].to_vec(),
                    course: Course {
                        from: self.look_of(actor, stage.now),
                        began,
                        lasts: if within.is_some() {
                            lasts
                        } else {
                            lasts * 3 / 4
                        },
                        within,
                    },
                    to: actor.aside(way),
                    actor: actor.clone(),
                    above,
                });
            }
        }

        self.gone.extend(gone);
        self.put_away.extend(stage.put_away.iter().copied());
        self.courses.retain(|who, _| cast.of(*who).is_some());
    }

    fn leave_the_lock(&self, wished: &Motion, now: Duration) -> Vec<Gone> {
        self.cast
            .actors
            .iter()
            .filter(|actor| actor.kind == Kind::Lock)
            .filter_map(|actor| {
                let (way, lasts) = self.way(wished, actor, Cause::Itself)?;

                Some(Gone {
                    actor: actor.clone(),
                    placed: self.cast.placed[actor.pieces.clone()].to_vec(),
                    course: Course {
                        from: actor.at_rest(),
                        began: now,
                        lasts,
                        within: None,
                    },
                    to: actor.aside(way),
                    above: Some(actor.who),
                })
            })
            .collect()
    }

    fn lay(&self, now: Duration, cast: &Cast) -> Vec<Laid> {
        let mut laid = Vec::with_capacity(cast.placed.len());
        let gone_above = |who: Option<Who>, laid: &mut Vec<Laid>| {
            for gone in self.gone.iter().filter(|gone| gone.above == who) {
                let look = gone.course.look(gone.to, now);

                lay_as(
                    &gone.placed,
                    gone.actor.lies,
                    look,
                    gone.course.within,
                    laid,
                );
            }
        };

        gone_above(None, &mut laid);

        for actor in &cast.actors {
            let pieces = &cast.placed[actor.pieces.clone()];

            match self
                .courses
                .get(&actor.who)
                .filter(|course| !course.is_over(now))
            {
                Some(course) => {
                    let look = course.look(actor.at_rest(), now);

                    lay_as(pieces, actor.lies, look, course.within, &mut laid);
                }

                None => laid.extend(pieces.iter().copied().map(Laid::of)),
            }

            gone_above(Some(actor.who), &mut laid);
        }

        for gone in &self.gone {
            let is_left_alone = gone.above.is_some_and(|who| cast.of(who).is_none());

            if is_left_alone {
                let look = gone.course.look(gone.to, now);

                lay_as(
                    &gone.placed,
                    gone.actor.lies,
                    look,
                    gone.course.within,
                    &mut laid,
                );
            }
        }

        laid
    }
}

impl Shell {
    pub fn moves_as(&mut self, wished: Motion) {
        self.moving.is_as(wished);
    }

    pub(super) fn set_in_motion(&mut self) {
        let Some(wished) = self.moving.wished.filter(|wished| wished.is_on) else {
            self.moving = Moving {
                wished: self.moving.wished,
                ..Moving::default()
            };
            return;
        };
        let cast = self.cast();
        let screens: Vec<Rect> = self.screens.iter().map(|screen| screen.area).collect();
        let (put_away, elsewhere) = self.windows_out_of_sight();
        let mut moving = mem::take(&mut self.moving);

        let stage = Stage {
            now: self.now,
            desk: self.desktop.shown(),
            put_away: &put_away,
            elsewhere: &elsewhere,
        };

        if self.overview.is_some() || self.is_locked() || screens != moving.screens {
            moving.comes_to_rest();
        } else if moving.was_locked {
            moving.gone = moving.leave_the_lock(&wished, self.now);
        } else {
            moving.follow(&wished, &cast, &stage);
        }

        moving.put_away.retain(|window| put_away.contains(window));
        moving.put_away.extend(&put_away);
        moving.desk = self.desktop.shown();
        moving.screens = screens;
        moving.was_locked = self.is_locked();
        moving.cast = cast;
        self.moving = moving;
    }

    fn windows_out_of_sight(&self) -> (HashSet<WindowId>, HashSet<WindowId>) {
        let hidden = self
            .toplevels
            .keys()
            .filter_map(|window| self.desktop.window(*window));
        let (put_away, others): (Vec<&Window>, Vec<&Window>) =
            hidden.partition(|window| window.is_minimized);
        let elsewhere = others
            .into_iter()
            .filter(|window| !self.desktop.is_here(window.id));

        (
            put_away.into_iter().map(|window| window.id).collect(),
            elsewhere.map(|window| window.id).collect(),
        )
    }

    pub(super) fn keep_moving(&mut self) {
        let is_moving = self.moving.is_going_on(self.now);

        if is_moving || self.moving.was_moving {
            self.stale.join(Stale::Everywhere);
        }

        if !is_moving {
            self.moving.comes_to_rest();
        }

        self.moving.was_moving = is_moving;
    }

    pub(super) fn is_something_moving_on(&self, screen: Rect) -> bool {
        self.moving.is_on(screen, self.now)
    }

    pub(super) fn laid_as_it_moves(&self) -> Vec<Laid> {
        let cast = self.cast();

        if self.moving.is_going_on(self.now) && !self.is_locked() {
            self.moving.lay(self.now, &cast)
        } else {
            cast.placed.into_iter().map(Laid::of).collect()
        }
    }
}

fn lay_as(pieces: &[Placed], lies: Rect, look: Look, within: Option<Rect>, laid: &mut Vec<Laid>) {
    laid.extend(
        pieces
            .iter()
            .map(|placed| Placed {
                opacity: placed.opacity * look.opacity,
                ..placed.carried(lies, look.area)
            })
            .filter_map(|placed| match within {
                Some(within) => clipped(placed, within),
                None => Some(placed),
            })
            .map(Laid::of),
    );
}
