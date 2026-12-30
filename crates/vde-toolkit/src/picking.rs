use std::{collections::BTreeSet, path::PathBuf, rc::Rc};

use vde_core::Picture;
use vde_widgets::Rect;

use crate::element::{Menus, Turned};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Only(usize),
    Also(usize),
    UpTo(usize),
    Within { items: Vec<usize>, keeps: bool },
    All,
    Nothing,
    Open(usize),
    OpenElsewhere(usize),
    Letter(char),
    Out,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chosen {
    items: BTreeSet<usize>,
    kept: Option<BTreeSet<usize>>,
    from: Option<usize>,
    stands_at: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Carried {
    pub paths: Vec<PathBuf>,
    pub seen: Option<Picture>,
}

#[derive(Clone)]
pub struct Picks<M> {
    pub chosen: Rc<Chosen>,
    pub said: Turned<M, Pick>,
    pub menu: Option<Menus<M>>,
    pub gives: Option<Rc<dyn Fn() -> Carried>>,
}

#[derive(Clone)]
pub struct Listed<M> {
    pub rect: Rect,
    pub count: usize,
    pub columns: usize,
    pub step: (f32, f32),
    pub size: (f32, f32),
    pub picks: Picks<M>,
}

impl Chosen {
    pub fn only(at: usize) -> Self {
        Self {
            items: BTreeSet::from([at]),
            kept: None,
            from: Some(at),
            stands_at: Some(at),
        }
    }

    pub fn these(items: impl IntoIterator<Item = usize>) -> Self {
        let items: BTreeSet<usize> = items.into_iter().collect();
        let first = items.first().copied();

        Self {
            items,
            kept: None,
            from: first,
            stands_at: first,
        }
    }

    pub fn holds(&self, at: usize) -> bool {
        self.items.contains(&at)
    }

    pub fn items(&self) -> impl Iterator<Item = usize> {
        self.items.iter().copied()
    }

    pub fn count(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub const fn stands_at(&self) -> Option<usize> {
        self.stands_at
    }

    #[must_use]
    pub fn moved(&self, to: impl Fn(usize) -> Option<usize>) -> Self {
        let moved = |items: &BTreeSet<usize>| items.iter().filter_map(|at| to(*at)).collect();

        Self {
            items: moved(&self.items),
            kept: self.kept.as_ref().map(moved),
            from: self.from.and_then(&to),
            stands_at: self.stands_at.and_then(&to),
        }
    }

    pub fn take(&mut self, pick: &Pick, count: usize) {
        match pick {
            Pick::Within { items, keeps } => {
                let kept = self.kept.get_or_insert_with(|| {
                    if *keeps {
                        std::mem::take(&mut self.items)
                    } else {
                        BTreeSet::new()
                    }
                });

                self.items = kept.iter().chain(items).copied().collect();
                self.stands_at = items.last().copied().or(self.stands_at);
                return;
            }

            Pick::Only(at) | Pick::Open(at) | Pick::OpenElsewhere(at) => {
                *self = Self::only(*at);
            }

            Pick::Also(at) => {
                if !self.items.remove(at) {
                    self.items.insert(*at);
                }

                self.from = Some(*at);
                self.stands_at = Some(*at);
            }

            Pick::UpTo(at) => {
                let from = self.from.unwrap_or(*at);

                self.items = (from.min(*at)..=from.max(*at)).collect();
                self.from = Some(from);
                self.stands_at = Some(*at);
            }

            Pick::All => self.items = (0..count).collect(),
            Pick::Nothing => self.items.clear(),
            Pick::Letter(_) | Pick::Out => {}
        }

        self.kept = None;
    }
}

impl<M> Listed<M> {
    pub fn rect_of(&self, at: usize) -> Rect {
        Rect::new(
            self.rect.x + (at % self.columns) as f32 * self.step.0,
            self.rect.y + (at / self.columns) as f32 * self.step.1,
            self.size.0,
            self.size.1,
        )
    }

    pub fn within(&self, band: Rect) -> Vec<usize> {
        let meets = |at: &usize| {
            let item = self.rect_of(*at);

            item.x < band.right()
                && band.x < item.right()
                && item.y < band.bottom()
                && band.y < item.bottom()
        };
        let row = |y: f32| ((y - self.rect.y) / self.step.1).floor().max(0.0) as usize;
        let (first, last) = (row(band.y), row(band.bottom()) + 1);

        (first * self.columns..self.count.min(last * self.columns))
            .filter(meets)
            .collect()
    }

    pub fn beside(&self, right: isize, down: isize) -> Option<usize> {
        let last = self.count.checked_sub(1)?;
        let Some(at) = self.picks.chosen.stands_at().filter(|at| *at <= last) else {
            return Some(if right > last as isize { last } else { 0 });
        };
        let row = down.saturating_mul(self.columns as isize);

        let next = at.saturating_add_signed(right).saturating_add_signed(row);

        if next > last {
            let is_in_the_last_row = at / self.columns == last / self.columns;

            Some(if is_in_the_last_row && down == 1 {
                at
            } else {
                last
            })
        } else if down < 0 && (at as isize) < -row {
            Some(at % self.columns)
        } else {
            Some(next)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use vde_widgets::Rect;

    use super::{Chosen, Listed, Pick, Picks};

    fn after(picks: &[Pick]) -> Vec<usize> {
        let mut chosen = Chosen::default();

        for pick in picks {
            chosen.take(pick, 10);
        }

        chosen.items().collect()
    }

    fn listed(stands_at: Option<usize>) -> Listed<Pick> {
        Listed {
            rect: Rect::new(10.0, 20.0, 300.0, 1000.0),
            count: 10,
            columns: 4,
            step: (50.0, 60.0),
            size: (48.0, 58.0),
            picks: Picks {
                chosen: Rc::new(stands_at.map(Chosen::only).unwrap_or_default()),
                said: Rc::new(|pick| pick),
                menu: None,
                gives: None,
            },
        }
    }

    #[test]
    fn items_are_picked_one_by_one_up_to_another_or_all_at_once() {
        assert_eq!(after(&[Pick::Only(3), Pick::Only(5)]), [5]);
        assert_eq!(after(&[Pick::Only(3), Pick::Also(5), Pick::Also(3)]), [5]);
        assert_eq!(
            after(&[Pick::Only(3), Pick::UpTo(5), Pick::UpTo(2)]),
            [2, 3]
        );
        assert_eq!(after(&[Pick::All]).len(), 10);
        assert_eq!(after(&[Pick::All, Pick::Nothing]), []);
    }

    #[test]
    fn a_band_picks_what_is_in_it_now_and_keeps_what_was_picked_before_it() {
        let within = |items: &[usize], keeps| Pick::Within {
            items: items.to_vec(),
            keeps,
        };

        assert_eq!(
            after(&[Pick::Only(9), within(&[1, 2], true), within(&[1], true)]),
            [1, 9]
        );
        assert_eq!(after(&[Pick::Only(9), within(&[1, 2], false)]), [1, 2]);
    }

    #[test]
    fn what_is_chosen_goes_along_when_the_items_move() {
        let mut chosen = Chosen::only(3);

        chosen.take(&Pick::UpTo(5), 10);

        let moved = chosen.moved(|at| (at != 4).then_some(at + 1));

        assert_eq!(moved.items().collect::<Vec<usize>>(), [4, 6]);
        assert_eq!(moved.stands_at(), Some(6));
    }

    #[test]
    fn a_band_over_a_grid_meets_the_cells_below_it() {
        let listed = listed(None);

        assert_eq!(
            listed.within(Rect::new(70.0, 30.0, 60.0, 60.0)),
            [1, 2, 5, 6]
        );
        assert_eq!(
            listed.within(Rect::new(0.0, 0.0, 400.0, 900.0)).len(),
            listed.count
        );
        assert!(
            listed
                .within(Rect::new(0.0, 500.0, 400.0, 900.0))
                .is_empty()
        );
    }

    #[test]
    fn keys_go_through_a_grid_and_stop_at_its_ends() {
        let from = |at, right, down| listed(Some(at)).beside(right, down).unwrap();

        assert_eq!(listed(None).beside(1, 0), Some(0));
        assert_eq!(from(3, 1, 0), 4);
        assert_eq!(from(0, -1, 0), 0);
        assert_eq!(from(5, 0, -1), 1);
        assert_eq!(from(2, 0, -1), 2);
        assert_eq!(from(5, 0, 1), 9);
        assert_eq!(from(7, 0, 1), 9);
        assert_eq!(from(8, 0, 1), 8);
        assert_eq!(from(1, 0, 10), 9);
        assert_eq!(from(9, 0, -10), 1);
    }
}
