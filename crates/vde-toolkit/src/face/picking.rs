use std::time::Instant;

use vde_core::{Key, KeyEvent, Keypad, Modifiers};
use vde_wayland::PointerButton;
use vde_widgets::Rect;

use super::{Face, Holding};
use crate::{
    app::App,
    page::Deed,
    picking::{Listed, Pick},
};

const MOVES_A_BAND: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub list: u64,
    from: (f32, f32),
    to: (f32, f32),
    keeps: bool,
    has_moved: bool,
}

impl Band {
    pub fn shown(&self) -> Option<Rect> {
        self.has_moved.then(|| {
            Rect::new(
                self.from.0.min(self.to.0),
                self.from.1.min(self.to.1),
                (self.from.0 - self.to.0).abs(),
                (self.from.1 - self.to.1).abs(),
            )
        })
    }
}

impl<A: App> Face<A> {
    pub fn holds(&mut self, held: Modifiers) {
        self.keys_held = held.without_locks();
    }

    fn list(&self, who: u64) -> Option<Listed<A::Message>> {
        match self.page.of(who)?.deed.clone() {
            Deed::Picks(listed) => Some(listed),
            _ => None,
        }
    }

    fn pick(&mut self, list: u64, pick: Pick, now: Instant) {
        if let Some(listed) = self.list(list) {
            self.say((listed.picks.said)(pick), now);
        }
    }

    pub(super) fn press_an_item(
        &mut self,
        (who, list, at): (u64, u64, usize),
        button: PointerButton,
        place: (f32, f32),
        is_again: bool,
        now: Instant,
    ) {
        let Some(listed) = self.list(list) else {
            return;
        };
        let is_chosen = listed.picks.chosen.holds(at);
        let has = |modifier: Modifiers| self.keys_held & modifier == modifier;

        self.focused = Some(list);

        match button {
            PointerButton::Left if is_again => self.pick(list, Pick::Open(at), now),

            PointerButton::Left if has(Modifiers::CONTROL) => {
                self.pick(list, Pick::Also(at), now);
            }

            PointerButton::Left if has(Modifiers::SHIFT) => self.pick(list, Pick::UpTo(at), now),

            PointerButton::Left => {
                self.holding = Some(Holding::Item {
                    list,
                    at,
                    from: place,
                });

                if !is_chosen {
                    self.pick(list, Pick::Only(at), now);
                }
            }

            PointerButton::Middle => self.pick(list, Pick::OpenElsewhere(at), now),

            PointerButton::Right => {
                if !is_chosen {
                    self.pick(list, Pick::Only(at), now);
                    self.settle(now);
                }

                self.open_the_menu(who, place, false);
            }

            _ => {}
        }
    }

    pub(super) fn press_a_list(
        &mut self,
        list: u64,
        button: PointerButton,
        place: (f32, f32),
        now: Instant,
    ) {
        let Some(listed) = self.list(list) else {
            return;
        };
        let keeps = self.keys_held & Modifiers::CONTROL == Modifiers::CONTROL;

        self.focused = Some(list);

        if !keeps {
            self.pick(list, Pick::Nothing, now);
        }

        match button {
            PointerButton::Left => {
                let from = (place.0 - listed.rect.x, place.1 - listed.rect.y);

                self.holding = Some(Holding::Band(Band {
                    list,
                    from,
                    to: from,
                    keeps,
                    has_moved: false,
                }));
            }

            PointerButton::Right => {
                self.settle(now);
                self.open_the_menu(list, place, false);
            }

            _ => {}
        }
    }

    pub(super) fn let_go_of_an_item(&mut self, list: u64, at: usize, now: Instant) {
        let is_one_of_several = self
            .list(list)
            .is_some_and(|listed| listed.picks.chosen.count() > 1);

        if is_one_of_several {
            self.pick(list, Pick::Only(at), now);
        }
    }

    pub(super) fn stretch(&mut self, band: Band, (x, y): (f32, f32), now: Instant) {
        const PART_OF_THE_WAY: f32 = 0.25;

        let Some(listed) = self.list(band.list) else {
            return;
        };
        let view = self
            .page
            .region_of(band.list)
            .map_or(self.page.view, |region| region.view);
        let beyond = (y - view.bottom()).max(0.0) + (y - view.y).min(0.0);

        if beyond != 0.0 {
            self.scroll_a_list(band.list, (beyond * PART_OF_THE_WAY).round());
        }

        let to = (x - listed.rect.x, y - listed.rect.y);
        let has_moved = band.has_moved
            || (to.0 - band.from.0).hypot(to.1 - band.from.1)
                > self.measure_for_the_page().of(MOVES_A_BAND);

        let band = Band {
            to,
            has_moved,
            ..band
        };

        self.holding = Some(Holding::Band(band));

        if let Some(shown) = band.shown() {
            let items = listed.within(shown.moved(listed.rect.x, listed.rect.y));
            let keeps = band.keeps;

            self.pick(band.list, Pick::Within { items, keeps }, now);
        }
    }

    fn scroll_a_list(&mut self, list: u64, by: f32) {
        if let Some(region) = self.page.region_of(list) {
            let scrolled = (region.scrolled + by).clamp(0.0, region.most);

            self.regions.insert(region.key.clone(), scrolled);
        } else {
            self.scrolled = (self.scrolled + by).clamp(0.0, self.page.most);
        }
    }

    pub(super) fn walk_through_a_list(&mut self, event: &KeyEvent, now: Instant) -> bool {
        const A_PAGE: isize = 6;
        const FAR: isize = isize::MAX / 4096;

        let list = if self.is_typing_in_a_field() {
            self.page.only_list()
        } else {
            self.focused.or_else(|| self.page.only_list())
        };
        let Some((list, listed)) = list.and_then(|list| Some((list, self.list(list)?))) else {
            return false;
        };
        let held = event.modifiers.without_locks();
        let stands_at = listed.picks.chosen.stands_at();
        let opens = matches!(event.key, Key::Enter | Key::Keypad(Keypad::Enter));

        let next = match event.key {
            Key::Left | Key::Keypad(Keypad::Left) => listed.beside(-1, 0),
            Key::Right | Key::Keypad(Keypad::Right) => listed.beside(1, 0),
            Key::Up | Key::Keypad(Keypad::Up) => listed.beside(0, -1),
            Key::Down | Key::Keypad(Keypad::Down) => listed.beside(0, 1),
            Key::PageUp | Key::Keypad(Keypad::PageUp) => listed.beside(0, -A_PAGE),
            Key::PageDown | Key::Keypad(Keypad::PageDown) => listed.beside(0, A_PAGE),
            Key::Home | Key::Keypad(Keypad::Home) => listed.beside(-FAR, 0),
            Key::End | Key::Keypad(Keypad::End) => listed.beside(FAR, 0),
            _ => None,
        };

        let pick = match (next, held) {
            (Some(next), Modifiers::NONE) => Pick::Only(next),
            (Some(next), Modifiers::SHIFT) => Pick::UpTo(next),
            (Some(_), _) => return false,

            (None, Modifiers::NONE) if opens => match stands_at {
                Some(at) => Pick::Open(at),
                None => return false,
            },

            (None, Modifiers::CONTROL) if event.key == Key::Letter('a') => Pick::All,
            (None, Modifiers::CONTROL) if event.key == Key::Letter(' ') => match stands_at {
                Some(at) => Pick::Also(at),
                None => return false,
            },
            (None, Modifiers::NONE) if event.key == Key::Escape => Pick::Nothing,
            (None, Modifiers::NONE) if event.key == Key::Backspace => Pick::Out,

            (None, Modifiers::NONE) if event.key == Key::Menu => {
                self.open_a_menu_in_a_list(list, &listed);
                return true;
            }

            (None, Modifiers::NONE | Modifiers::SHIFT) => match event.text.chars().next() {
                Some(letter) if !letter.is_control() => Pick::Letter(letter),
                _ => return false,
            },

            _ => return false,
        };

        self.focused = Some(list);
        self.pick(list, pick, now);
        true
    }

    fn open_a_menu_in_a_list(&mut self, list: u64, listed: &Listed<A::Message>) {
        let chosen = &listed.picks.chosen;
        let item = chosen
            .stands_at()
            .filter(|at| chosen.holds(*at))
            .and_then(|at| {
                let who = self.page.item_of(list, at)?;

                Some((who, listed.rect_of(at)))
            });
        let aside = self.measure_for_the_page().of(20.0);

        match item {
            Some((who, rect)) => {
                self.open_the_menu(who, (rect.x + aside, rect.y + rect.height / 2.0), true);
            }

            None => {
                self.open_the_menu(list, (listed.rect.x + aside, listed.rect.y + aside), true);
            }
        }
    }

    pub(super) fn shows_where_it_stands(&mut self) -> bool {
        const MARGIN: f32 = 6.0;

        let mut has_scrolled = false;

        for (list, listed) in self.page.lists() {
            let stands_at = listed.picks.chosen.stands_at();
            let before = self.stood.insert(list, stands_at);
            let Some(at) = stands_at.filter(|_| before.is_none_or(|before| before != stands_at))
            else {
                continue;
            };

            if matches!(self.holding, Some(Holding::Band(_))) {
                continue;
            }

            let scrolled = self.page.scrolled_to(
                list,
                listed.rect_of(at),
                self.measure_for_the_page().of(MARGIN),
            );

            match self.page.region_of(list) {
                Some(region) if region.scrolled != scrolled => {
                    self.regions.insert(region.key.clone(), scrolled);
                    has_scrolled = true;
                }

                None if self.scrolled != scrolled => {
                    self.scrolled = scrolled;
                    has_scrolled = true;
                }

                _ => {}
            }
        }

        has_scrolled
    }
}
