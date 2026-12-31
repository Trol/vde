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
    Menu {
        grows_from: Option<Point>,
        shows_windows: bool,
    },
    At(Edge),
    Ground,
    Lock,
    Cover,
    Carried,
    AtTheText,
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
pub(super) struct Look {
    pub area: Rect,
    pub opacity: f32,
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
    PutAway { button: Option<Rect> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Curve {
    Settles,
    IntoTheButton,
    OutOfTheButton,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Course {
    pub from: Look,
    pub began: Duration,
    pub lasts: Duration,
    pub curve: Curve,
    pub within: Option<Rect>,
}

#[derive(Debug)]
struct Gone {
    actor: Actor,
    placed: Vec<Placed>,
    course: Course,
    to: Look,
    above: Option<Who>,
}

#[derive(Clone, Copy, Debug)]
struct Free {
    area: Rect,
    since: Option<Duration>,
}

#[derive(Debug, Default)]
pub struct Moving {
    wished: Option<Motion>,
    cast: Cast,
    shown: Vec<u32>,
    screens: Vec<Rect>,
    free: Vec<Free>,
    put_away: HashSet<WindowId>,
    courses: HashMap<Who, Course>,
    gone: Vec<Gone>,
    was_moving: bool,
    was_locked: bool,
}

struct Stage<'a> {
    now: Duration,
    made_room: Vec<Rect>,
    turned: Vec<(Rect, bool)>,
    put_away: &'a HashSet<WindowId>,
    elsewhere: &'a HashSet<WindowId>,
    buttons: &'a HashMap<WindowId, Rect>,
}

impl Kind {
    const fn placement(self) -> Option<Placement> {
        match self {
            Self::Window { placement, .. } => Some(placement),
            _ => None,
        }
    }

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

    const fn grew_from(&self) -> Option<(Rect, Point)> {
        match self.kind {
            Kind::Menu {
                grows_from: Some(from),
                ..
            } => Some((self.goes, from)),
            _ => None,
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
        let is_put = placement != Placement::Floating || self.goes.size == before.goes.size;

        self.goes != before.goes && (placement != former || is_put && !is_led)
    }

    const fn shows_windows(&self) -> bool {
        matches!(
            self.kind,
            Kind::Menu {
                shows_windows: true,
                ..
            }
        )
    }

    fn is_the_panel_on(&self, screen: Rect) -> bool {
        matches!((self.kind, self.who), (Kind::At(_), Who::Of(_)))
            && self.screen == screen
            && (self.goes.size.width == screen.size.width
                || self.goes.size.height == screen.size.height)
    }

    fn glides_from(&self, before: &Self) -> bool {
        self.shows_windows() && before.shows_windows() && self.goes != before.goes
    }

    fn takes_the_place_of(&self, before: &Self) -> bool {
        self.shows_windows() && before.shows_windows() && self.goes == before.goes
    }

    fn keeps_its_placement(&self, before: &Self) -> bool {
        self.kind.placement() == before.kind.placement()
            && self.kind.placement() != Some(Placement::Floating)
            && self.screen == before.screen
    }

    fn aside(&self, way: Way) -> Look {
        const SMALLER: i32 = 18;
        const LOWER: i32 = 28;

        let Rect { origin, size } = self.goes;

        let (area, opacity) = match way {
            Way::Grows => {
                let (across, down) = (size.width / SMALLER, size.height / SMALLER);
                let from = match self.kind {
                    Kind::Menu {
                        grows_from: Some(from),
                        ..
                    } => from,
                    _ => Point {
                        x: origin.x + size.width / 2,
                        y: origin.y + size.height / 2,
                    },
                };

                (
                    Rect::new(
                        origin.x + (from.x - origin.x) / SMALLER,
                        origin.y + (from.y - origin.y) / SMALLER,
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

    fn grows_as_before(&mut self, before: &Self) {
        for actor in &mut self.actors {
            let Kind::Menu {
                grows_from: Some(from),
                ..
            } = &mut actor.kind
            else {
                continue;
            };
            let Some((former, then)) = before.of(actor.who).and_then(Actor::grew_from) else {
                continue;
            };
            let now = actor.goes;

            *from = Point {
                x: (then.x + now.origin.x - former.origin.x).clamp(now.origin.x, now.right()),
                y: (then.y + now.origin.y - former.origin.y).clamp(now.origin.y, now.bottom()),
            };
        }
    }

    fn below_which_landings_are_shown(&self) -> Option<Who> {
        let windows = || {
            self.actors
                .iter()
                .rev()
                .filter(|actor| matches!(actor.kind, Kind::Window { .. }))
        };

        windows()
            .find(|actor| actor.kind.is_led_by_hand())
            .or_else(|| windows().next())
            .map(|actor| actor.who)
    }

    fn above_the_panel(&self, actor: &Actor, otherwise: Option<Who>) -> Option<Who> {
        let place = |who: Who| self.actors.iter().position(|actor| actor.who == who);
        let panel = self
            .actors
            .iter()
            .rfind(|other| other.is_the_panel_on(actor.screen))
            .map(|panel| panel.who);

        if otherwise.and_then(place) > panel.and_then(place) {
            otherwise
        } else {
            panel
        }
    }

    fn holds(&self, surface: SurfaceId) -> bool {
        self.placed.iter().any(|placed| placed.surface == surface)
    }
}

impl Look {
    fn toward(self, to: Self, share: f64) -> Self {
        self.toward_by(to, share, share)
    }

    fn toward_by(self, to: Self, share: f64, shown: f64) -> Self {
        Self {
            area: between(self.area, to.area, share),
            opacity: (f64::from(self.opacity)
                + f64::from(to.opacity - self.opacity) * shown.min(1.0))
                as f32,
        }
    }
}

impl Course {
    pub const fn is_over(&self, now: Duration) -> bool {
        now.saturating_sub(self.began).as_nanos() >= self.lasts.as_nanos()
    }

    pub fn look(&self, to: Look, now: Duration) -> Look {
        const STAYS_SEEN_FOR: f64 = 0.45;
        const IS_SEEN_AFTER: f64 = 0.35;

        if self.is_over(now) {
            return to;
        }

        let gone = now.saturating_sub(self.began).as_secs_f64() / self.lasts.as_secs_f64();
        let gone = gone.min(1.0);

        match self.curve {
            Curve::Settles => self.from.toward(to, 1.0 - (1.0 - gone).powi(3)),

            Curve::IntoTheButton => {
                let begun = gone * gone * (3.0 - 2.0 * gone);
                let faded = ((gone - STAYS_SEEN_FOR) / (1.0 - STAYS_SEEN_FOR)).max(0.0);

                self.from
                    .toward_by(to, 1.0 - (1.0 - begun).powf(1.5), faded * faded)
            }

            Curve::OutOfTheButton => {
                self.from
                    .toward_by(to, 1.0 - (1.0 - gone).powi(4), gone / IS_SEEN_AFTER)
            }
        }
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

    fn moves_on(&self, screen: Rect, now: Duration) -> bool {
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

    pub(super) fn is_on(&self) -> bool {
        self.wished.is_some_and(|wished| wished.is_on)
    }

    pub(super) fn has_arrived(&self, surface: SurfaceId, now: Duration) -> bool {
        let who = Who::Of(surface);

        self.cast.of(who).is_some()
            && self
                .courses
                .get(&who)
                .is_none_or(|course| course.is_over(now))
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

            (Kind::Window { .. }, Cause::PutAway { button }) => (
                comes(wished.windows).map(|_| {
                    Way::Into(button.map_or_else(
                        || self.in_the_panel(actor),
                        |button| within_the_button(button, actor.goes.size),
                    ))
                }),
                wished.windows_last * 3 / 2,
            ),

            (Kind::Window { .. }, Cause::Itself) => (comes(wished.windows), wished.windows_last),
            (Kind::Menu { .. }, _) => (comes(wished.menus), wished.menus_last),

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
            (Kind::Cover | Kind::Carried | Kind::AtTheText, _) => (None, 0),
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
            .find(|other| other.is_the_panel_on(actor.screen))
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

        for actor in &cast.actors {
            let turned = stage
                .turned_on(actor.screen)
                .filter(|_| actor.kind.has_a_desk());
            let within = turned.map(|_| actor.screen);

            if let Some(before) = self.cast.of(actor.who) {
                let lasts = wished.lasts(wished.sizes_last);

                if actor.kind.is_led_by_hand() && actor.kind.placement() == before.kind.placement()
                {
                    self.courses
                        .retain(|who, course| *who != actor.who || !course.is_over(stage.now));
                } else if wished.sizes_move && lasts > Duration::ZERO && actor.glides_from(before) {
                    let seen = self.look_of(before, stage.now);

                    self.courses.insert(
                        actor.who,
                        Course {
                            from: Look {
                                area: centred_on(actor.goes, seen.area),
                                ..seen
                            },
                            began,
                            lasts,
                            curve: Curve::Settles,
                            within: None,
                        },
                    );
                } else if wished.sizes_move
                    && lasts > Duration::ZERO
                    && actor.moves_by_itself(before)
                {
                    let mut from = self.look_of(before, stage.now);

                    if stage.made_room.contains(&actor.screen) && actor.keeps_its_placement(before)
                    {
                        let is_on_its_way = self
                            .courses
                            .get(&actor.who)
                            .is_some_and(|course| !course.is_over(stage.now));

                        if is_on_its_way || from.area.origin == actor.goes.origin {
                            continue;
                        }

                        from.area.size = actor.goes.size;
                    }

                    self.courses.insert(
                        actor.who,
                        Course {
                            from,
                            began,
                            lasts,
                            curve: Curve::Settles,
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
            let cause = match turned {
                Some(is_backwards) => Cause::AnotherDesk { is_backwards },
                None if was_put_away => stage.put_away(actor.who),
                None => Cause::Itself,
            };
            let leaving = self
                .gone
                .iter()
                .position(|gone| {
                    gone.actor.who == actor.who || actor.takes_the_place_of(&gone.actor)
                })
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
                        curve: match cause {
                            Cause::PutAway { .. } => Curve::OutOfTheButton,
                            _ => Curve::Settles,
                        },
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
                Who::Window(window) if stage.put_away.contains(&window) => {
                    stage.put_away(actor.who)
                }

                Who::Window(window) if stage.elsewhere.contains(&window) => {
                    match stage.turned_on(actor.screen) {
                        Some(is_backwards) => Cause::AnotherDesk {
                            is_backwards: !is_backwards,
                        },
                        None => Cause::Itself,
                    }
                }

                _ => Cause::Itself,
            };

            if actor.kind == Kind::Ground || actor.kind.is_led_by_hand() {
                continue;
            }

            if let Some((way, lasts)) = self.way(wished, actor, cause) {
                let within = matches!(cause, Cause::AnotherDesk { .. }).then_some(actor.screen);
                let is_put_away = matches!(cause, Cause::PutAway { .. });

                gone.push(Gone {
                    placed: self.cast.placed[actor.pieces.clone()].to_vec(),
                    course: Course {
                        from: self.look_of(actor, stage.now),
                        began,
                        lasts: if within.is_some() || is_put_away {
                            lasts
                        } else {
                            lasts * 3 / 4
                        },
                        curve: if is_put_away {
                            Curve::IntoTheButton
                        } else {
                            Curve::Settles
                        },
                        within,
                    },
                    to: actor.aside(way),
                    actor: actor.clone(),
                    above: if is_put_away {
                        cast.above_the_panel(actor, above)
                    } else {
                        above
                    },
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
                        curve: Curve::Settles,
                        within: None,
                    },
                    to: actor.aside(way),
                    above: Some(actor.who),
                })
            })
            .collect()
    }

    fn comes_out_of_its_button(&self, who: Who, now: Duration) -> bool {
        self.courses
            .get(&who)
            .is_some_and(|course| course.curve == Curve::OutOfTheButton && !course.is_over(now))
    }

    fn lay_an_actor(&self, cast: &Cast, actor: &Actor, now: Duration, laid: &mut Vec<Laid>) {
        let pieces = &cast.placed[actor.pieces.clone()];

        match self
            .courses
            .get(&actor.who)
            .filter(|course| !course.is_over(now))
        {
            Some(course) => {
                let look = course.look(actor.at_rest(), now);

                lay_as(pieces, actor.lies, look, course.within, laid);
            }

            None => laid.extend(pieces.iter().copied().map(Laid::of)),
        }
    }

    fn lay(&self, now: Duration, cast: &Cast, indicated: Option<Laid>) -> Vec<Laid> {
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

        let below = cast.below_which_landings_are_shown();
        let mut indicated = indicated;
        let mut above_the_panels: Vec<(Who, &Actor)> = Vec::new();

        gone_above(None, &mut laid);

        for actor in &cast.actors {
            if Some(actor.who) == below {
                laid.extend(indicated.take());
            }

            let rises_above = self
                .comes_out_of_its_button(actor.who, now)
                .then(|| cast.above_the_panel(actor, Some(actor.who)))
                .flatten()
                .filter(|who| *who != actor.who);

            match rises_above {
                Some(panel) => above_the_panels.push((panel, actor)),
                None => self.lay_an_actor(cast, actor, now, &mut laid),
            }

            for (_, actor) in above_the_panels.extract_if(.., |(panel, _)| *panel == actor.who) {
                self.lay_an_actor(cast, actor, now, &mut laid);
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
        const FOLLOWS_WITHIN: Duration = Duration::from_millis(400);

        let Some(wished) = self.moving.wished.filter(|wished| wished.is_on) else {
            self.moving = Moving {
                wished: self.moving.wished,
                ..Moving::default()
            };
            return;
        };
        let mut cast = self.cast();
        let screens: Vec<Rect> = self.screens.iter().map(|screen| screen.area).collect();
        let shown: Vec<u32> = self
            .screens
            .iter()
            .map(|screen| self.desktop.shown_on(&screen.shown.name))
            .collect();
        let (put_away, elsewhere) = self.windows_out_of_sight();
        let buttons = self.buttons_of_the_windows();
        let mut moving = mem::take(&mut self.moving);

        cast.grows_as_before(&moving.cast);

        let free: Vec<Free> = self
            .screens
            .iter()
            .enumerate()
            .map(|(at, screen)| {
                let area = self.free_on(screen);

                match moving.free.get(at) {
                    Some(before) if before.area == area => *before,

                    before => Free {
                        area,
                        since: before.map(|_| self.now),
                    },
                }
            })
            .collect();

        let stage = Stage {
            now: self.now,
            made_room: screens
                .iter()
                .zip(&free)
                .filter(|(_, free)| {
                    free.since
                        .is_some_and(|since| self.now.saturating_sub(since) < FOLLOWS_WITHIN)
                })
                .map(|(screen, _)| *screen)
                .collect(),
            turned: screens
                .iter()
                .zip(shown.iter().zip(&moving.shown))
                .filter(|(_, (now, before))| now != before)
                .map(|(screen, (now, before))| (*screen, now < before))
                .collect(),
            put_away: &put_away,
            elsewhere: &elsewhere,
            buttons: &buttons,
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
        moving.shown = shown;
        moving.screens = screens;
        moving.free = free;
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
        let is_moving = self.moving.is_going_on(self.now)
            || self.is_the_landing_moving()
            || self.is_what_is_carried_fading()
            || self.is_a_film_frame_fading();

        if is_moving || self.moving.was_moving {
            self.stale.join(Stale::Everywhere);
        }

        if !self.moving.is_going_on(self.now) {
            self.moving.comes_to_rest();
        }

        self.give_the_panels_their_place();
        self.forget_the_landing_once_unseen();
        self.forget_the_film_frames_once_unseen();

        self.moving.was_moving = is_moving;
    }

    pub(super) fn is_something_moving_on(&self, screen: Rect) -> bool {
        self.moving.moves_on(screen, self.now)
    }

    pub(super) fn laid_as_it_moves(&self) -> Vec<Laid> {
        let cast = self.cast();

        let indicated = self.landing_as_it_is_seen();

        if (self.moving.is_going_on(self.now) || indicated.is_some()) && !self.is_locked() {
            self.moving.lay(self.now, &cast, indicated)
        } else {
            cast.placed.into_iter().map(Laid::of).collect()
        }
    }
}

impl Stage<'_> {
    fn turned_on(&self, screen: Rect) -> Option<bool> {
        self.turned
            .iter()
            .find(|(turned, _)| *turned == screen)
            .map(|(_, is_backwards)| *is_backwards)
    }

    fn put_away(&self, who: Who) -> Cause {
        Cause::PutAway {
            button: match who {
                Who::Window(window) => self.buttons.get(&window).copied(),
                Who::Of(_) => None,
            },
        }
    }
}

const fn centred_on(area: Rect, on: Rect) -> Rect {
    Rect::new(
        on.origin.x + (on.size.width - area.size.width) / 2,
        on.origin.y + (on.size.height - area.size.height) / 2,
        area.size.width,
        area.size.height,
    )
}

fn within_the_button(button: Rect, window: Size) -> Rect {
    const LONGER_THAN_AN_ICON: i32 = 2;
    const OF_THE_BUTTON: f64 = 0.7;

    let Size { width, height } = button.size;

    let short = width.min(height);

    let across = if width > LONGER_THAN_AN_ICON * height {
        short / 2
    } else {
        width / 2
    };
    let share =
        f64::from(short) * OF_THE_BUTTON / f64::from(window.width.max(window.height).max(1));
    let length = |length: i32| ((f64::from(length) * share).round() as i32).max(1);
    let (wide, tall) = (length(window.width), length(window.height));

    Rect::new(
        button.origin.x + across - wide / 2,
        button.origin.y + height / 2 - tall / 2,
        wide,
        tall,
    )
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
