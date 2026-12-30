use std::time::{Duration, Instant};

use vde_core::Edge;
use vde_widgets::{Entrance, Ink, Menu, Rect, Size, Sketch};

use super::{Face, Over};
use crate::{
    app::{App, Place},
    element::{Element, Leaf},
    page::{Deed, Look, Page, stretches},
};

const AROUND_A_LEAF: f32 = 14.0;
const TELLS_AFTER: Duration = Duration::from_millis(450);
const AGAIN_WITHIN: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rise {
    pub number: u64,
    pub card: Rect,
    pub beside: Option<(Rect, Edge)>,
    pub takes_the_keys: bool,
}

#[derive(Clone, Debug)]
pub struct Open<M> {
    pub name: &'static str,
    pub leaf: Leaf<M>,
    who: u64,
    beside: Option<Rect>,
    focused: Option<u64>,
    scrolled: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hint {
    who: u64,
    text: String,
    beside: Rect,
    since: Instant,
    is_shown: bool,
}

impl<M> Open<M> {
    pub const fn scrolled_below(&self) -> f32 {
        self.scrolled
    }
}

impl<A: App> Face<A> {
    pub fn to_raise(&self) -> Option<Rise> {
        if !self.raises_menus {
            return None;
        }

        let rise = |card, beside, takes_the_keys| Rise {
            number: self.menus,
            card,
            beside,
            takes_the_keys,
        };
        let away = self.away_from_the_edge();

        match (&self.over, &self.hint) {
            (Some(Over::Menu(menu)), _) => Some(rise(
                menu.card(self.room_for_menus(), &self.measure),
                self.menu_beside.map(|beside| (beside, away)),
                true,
            )),
            (Some(Over::Leaf(open)), _) => Some(rise(
                self.card_of(open),
                open.beside.map(|beside| (beside, away)),
                true,
            )),
            (None, Some(hint)) if hint.is_shown => Some(rise(
                self.card_of_a_hint(&hint.text),
                Some((self.beside(hint.beside), away)),
                false,
            )),
            _ => None,
        }
    }

    pub fn is_put(&mut self, card: Rect) {
        if self.put != Some(card) {
            self.put = Some(card);
            self.is_stale = true;
            self.is_risen_unseen = true;
        }
    }

    pub fn close_what_is_raised(&mut self, now: Instant) {
        let was_of = match &self.over {
            Some(Over::Menu(_)) => self.menu_of,
            Some(Over::Leaf(open)) => Some(open.who),
            _ => None,
        };

        self.has_closed = was_of.map(|who| (who, now));
        self.hint = None;
        self.leave_what_is_raised();
    }

    pub(super) fn leave_what_is_raised(&mut self) {
        if let Some(over) = self
            .over
            .take_if(|over| matches!(over, Over::Menu(_) | Over::Leaf(_)))
        {
            if let Over::Leaf(open) = over {
                self.focused = open.focused;
                self.scrolled = open.scrolled;
                self.was_there.clear();
                self.fields.retain(|_, field| !field.is_secret());
                self.composing.clear();
                self.app.leaf_turned(open.name, false, &mut self.desk);
                self.view = self.app.view();
            }

            self.is_stale = true;
        }
    }

    pub(super) fn has_just_closed(&mut self, who: u64, now: Instant) -> bool {
        self.has_closed.take().is_some_and(|(closed, at)| {
            closed == who && now.saturating_duration_since(at) < AGAIN_WITHIN
        })
    }

    pub(super) fn begin_to_rise(&mut self) {
        self.menus += 1;
        self.put = None;
        self.hint = None;
        self.is_stale = true;
    }

    pub(super) fn raise_a_leaf(&mut self, name: &'static str, who: u64, beside: Option<Rect>) {
        self.leave_what_is_raised();

        self.app.leaf_turned(name, true, &mut self.desk);
        self.view = self.app.view();

        let Some(leaf) = self.app.leaf(name) else {
            return;
        };

        self.begin_to_rise();
        self.menu_beside = None;
        self.over = Some(Over::Leaf(Box::new(Open {
            name,
            leaf,
            who,
            beside,
            focused: self.focused.take(),
            scrolled: std::mem::take(&mut self.scrolled),
        })));
        self.was_there.clear();
        self.speed = None;
    }

    pub(super) fn raise_what_is_wished(&mut self) {
        let Some(leaf) = self.desk.raises.take() else {
            return;
        };

        if matches!(&self.over, Some(Over::Leaf(open)) if open.name == leaf) {
            self.leave_what_is_raised();
            return;
        }

        let from = self
            .page
            .targets
            .iter()
            .find(|target| matches!(target.deed, Deed::Raise(name) if name == leaf))
            .map(|target| (target.who, target.rect));

        match from {
            Some((who, rect)) => self.raise_a_leaf(leaf, who, Some(self.beside(rect))),
            None if self.app.place() == Place::Window => self.raise_a_leaf(leaf, 0, None),
            None => {}
        }
    }

    pub(super) fn turn_the_leaf_over(&mut self) {
        let Some(Over::Leaf(open)) = &mut self.over else {
            return;
        };

        match self.app.leaf(open.name) {
            Some(leaf) => {
                open.leaf = leaf;
                self.is_risen_unseen = true;
            }

            None => self.leave_what_is_raised(),
        }
    }

    pub(super) const fn has_a_leaf(&self) -> bool {
        matches!(self.over, Some(Over::Leaf(_)))
    }

    pub(super) const fn is_covered(&self) -> bool {
        self.over.is_some() && !self.has_a_leaf()
    }

    pub(super) fn view_in_use(&self) -> &Element<A::Message> {
        match &self.over {
            Some(Over::Leaf(open)) => &open.leaf.view,
            _ => &self.view,
        }
    }

    pub(super) fn room_for_menus(&self) -> Rect {
        const FAR: f32 = 1e5;

        match self.put {
            Some(card) => Menu::<A::Message>::window_for(card, &self.measure),
            None if self.raises_menus => Rect::new(-FAR, -FAR, 2.0 * FAR, 2.0 * FAR),
            None => self.room.window,
        }
    }

    pub(super) fn hint_at(&mut self, now: Instant) {
        let under = self
            .pointed
            .filter(|_| self.over.is_none() && self.holding.is_none())
            .and_then(|(x, y)| {
                let target = self.page.at(x, y)?;

                Some((target.who, target.told.clone()?, target.rect))
            });
        let was_shown = self.hint.as_ref().is_some_and(|hint| hint.is_shown);

        match under {
            Some((who, text, _))
                if self
                    .hint
                    .as_ref()
                    .is_some_and(|hint| hint.who == who && hint.text == text) => {}

            Some((who, text, beside)) if !text.is_empty() => {
                if was_shown {
                    self.menus += 1;
                    self.put = None;
                    self.is_stale = true;
                }

                self.hint = Some(Hint {
                    who,
                    text,
                    beside,
                    since: now,
                    is_shown: was_shown,
                });
            }

            _ => self.hint = None,
        }
    }

    pub(super) fn hint_due(&self) -> Option<Instant> {
        self.hint
            .as_ref()
            .filter(|hint| !hint.is_shown)
            .map(|hint| hint.since + TELLS_AFTER)
    }

    pub(super) fn show_the_hint(&mut self, now: Instant) {
        if self.hint_due().is_some_and(|due| due <= now) {
            self.menus += 1;
            self.put = None;
            self.menu_beside = None;
            self.is_stale = true;

            if let Some(hint) = &mut self.hint {
                hint.is_shown = true;
            }
        }
    }

    pub(super) fn beside(&self, target: Rect) -> Rect {
        let room = self.room.window;
        let gap = self.measure.of(6.0);

        match self.app.place() {
            Place::Panel {
                edge: Edge::Top | Edge::Bottom,
                ..
            } => Rect::new(
                target.x,
                room.y - gap,
                target.width,
                room.height + 2.0 * gap,
            ),
            Place::Panel { .. } => Rect::new(
                room.x - gap,
                target.y,
                room.width + 2.0 * gap,
                target.height,
            ),
            _ => target.inset(-gap),
        }
    }

    fn away_from_the_edge(&self) -> Edge {
        match self.app.place() {
            Place::Panel { edge, .. } => match edge {
                Edge::Bottom => Edge::Top,
                Edge::Top => Edge::Bottom,
                Edge::Left => Edge::Right,
                Edge::Right => Edge::Left,
            },
            _ => Edge::Bottom,
        }
    }

    fn card_of(&self, open: &Open<A::Message>) -> Rect {
        let around = (AROUND_A_LEAF, AROUND_A_LEAF);
        let width = self.measure.of(open.leaf.wide).round();
        let tallest = self.measure.of(open.leaf.tallest);

        let height = if stretches(&open.leaf.view) {
            tallest
        } else {
            Page::height_of(&open.leaf.view, width, around, &self.measure).min(tallest)
        };

        match open.beside {
            Some(beside) => Rect::new(beside.x, beside.bottom(), width, height.ceil()),

            None => {
                let centred = self.room.window.centered(width, height.ceil());

                Rect {
                    x: centred.x.round(),
                    y: centred.y.round(),
                    ..centred
                }
            }
        }
    }

    fn card_of_a_hint(&self, text: &str) -> Rect {
        let width = self.measure.width_in(Size::Small, text) + 2.0 * self.measure.of(9.0);
        let height = self.measure.small.height + 2.0 * self.measure.of(5.0);

        Rect::new(
            0.0,
            0.0,
            width.min(self.measure.of(420.0)).ceil(),
            height.ceil(),
        )
    }

    pub(super) fn draw_what_is_raised(&mut self, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let put = self.put;

        match &self.over {
            Some(Over::Menu(menu)) => menu.draw(self.room_for_menus(), on),

            Some(Over::Leaf(open)) => {
                let card = put.unwrap_or_else(|| self.card_of(open));

                on.enter(Entrance::Menu, (0.0, 0.0));
                on.card(card, wear.ground, on.of(12.0));

                let page = Page::drawn(
                    &open.leaf.view,
                    card,
                    self.scrolled,
                    &Look {
                        around: (AROUND_A_LEAF, AROUND_A_LEAF),
                        is_in_the_middle: false,
                        pointed: self.pointed,
                        focused: self.focused,
                        is_led_by_keys: self.is_led_by_keys,
                        held: self.held(),
                        fields: &self.fields,
                        regions: &self.regions,
                        band: None,
                        hung: None,
                        striking: self.striking,
                        shuffled: self.shuffled(),
                        raised: None,
                        bar_held: self.bar_held(),
                    },
                    on,
                );

                on.entered();
                self.scrolled = page.scrolled;
                self.page = page;
                self.keep_the_regions();
            }

            None => {
                if let Some(hint) = self.hint.as_ref().filter(|hint| hint.is_shown) {
                    let card = put.unwrap_or_else(|| self.card_of_a_hint(&hint.text));
                    let radius = on.of(7.0);
                    let thin = on.thin();
                    let ink = Ink::of(wear.text, wear.raised).small();

                    on.fill(card, wear.raised, radius);
                    on.border(card, wear.line, radius, thin);
                    on.middle(card, &hint.text, ink);
                }
            }

            Some(_) => {}
        }
    }
}
