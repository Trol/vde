use std::collections::BTreeMap;

use vde_config::{Lies, OwnPlace};
use vde_core::Size;
use vde_wm::{Placement, WindowId};

use super::{Shell, returning::Found};

impl Shell {
    pub fn opens_windows_by(&mut self, places: &BTreeMap<String, OwnPlace>) {
        if self.places != *places {
            self.places.clone_from(places);
        }
    }

    fn place_chosen_for(&self, window: WindowId) -> Option<&OwnPlace> {
        let toplevel = self.toplevels.get(&window)?;
        let is_a_part_of_another = toplevel.parent.is_some() || toplevel.is_modal;

        if self.places.is_empty()
            || toplevel.app_id.is_empty()
            || is_a_part_of_another
            || self.is_put_by_hand(window)
            || self.may_come_back(window)
        {
            return None;
        }

        self.places.get(&toplevel.app_id).or_else(|| {
            self.places
                .iter()
                .find(|(program, _)| program.eq_ignore_ascii_case(&toplevel.app_id))
                .map(|(_, place)| place)
        })
    }

    pub(super) fn decide_where_it_opens(&mut self, window: WindowId) {
        if let Some(place) = self.place_chosen_for(window).cloned() {
            self.takes_the_place_chosen_for_it(window, &place);
        }

        self.decide_whether_it_is_arranged(window);
    }

    fn takes_the_place_chosen_for_it(&mut self, window: WindowId, place: &OwnPlace) {
        let screen = place
            .screen
            .as_ref()
            .filter(|name| {
                self.screens
                    .iter()
                    .any(|screen| screen.shown.name == **name)
            })
            .cloned();
        let desk = place.desk().filter(|desk| *desk < self.desktop.desks());
        let free = screen
            .as_ref()
            .and_then(|name| {
                self.screens
                    .iter()
                    .find(|screen| screen.shown.name == *name)
            })
            .map(|screen| self.free_on(screen));
        let free = free.unwrap_or_else(|| {
            self.wanted_on(window)
                .map_or_else(|| self.free_in_use(), |screen| self.free_on(screen))
        });
        let Some(toplevel) = self.toplevels.get_mut(&window) else {
            return;
        };
        let can_be_resized = toplevel.can_be_resized();
        let size = place
            .size()
            .filter(|_| can_be_resized)
            .map(|(width, height)| {
                toplevel.bounded(Size {
                    width: length(width).min(free.size.width),
                    height: length(height).min(free.size.height),
                })
            });

        if let Some(lies) = place.lies.filter(|_| can_be_resized) {
            toplevel.wants(match lies {
                Lies::Floating => Placement::Floating,
                Lies::Maximized => Placement::Maximized,
                Lies::FullScreen => Placement::Fullscreen,
            });
        }

        toplevel.stays_loose = place.lies == Some(Lies::Floating);
        toplevel.floats_at = size;
        toplevel.opens_on = desk;

        if toplevel.wanted == Placement::Floating {
            toplevel.asked = size.or(toplevel.asked);
        }

        let is_moved = screen.is_some();

        if let Some(screen) = screen {
            toplevel.wanted_on = Some(screen);
        }

        let wanted = toplevel.wanted;
        let Some(found) = toplevel.found else {
            return;
        };
        let size = size.unwrap_or(found.floating.size);
        let is_as_it_was = !is_moved && size == found.floating.size;
        let floating = if is_as_it_was {
            found.floating
        } else {
            self.desktop.place_for(size, free)
        };

        if let Some(toplevel) = self.toplevels.get_mut(&window) {
            toplevel.found = Some(Found {
                floating,
                placement: wanted,
                desk: desk.or(found.desk),
                ..found
            });
        }
    }

    pub(super) fn is_called(&mut self, window: WindowId) {
        let is_open = self.desktop.window(window).is_some();

        if let Some(toplevel) = self.toplevels.get_mut(&window) {
            toplevel.is_called = !is_open;
        }

        self.bring(window);
    }

    pub(super) fn comes_where_it_was_called(&mut self, window: WindowId) {
        let Some(toplevel) = self.toplevels.get_mut(&window) else {
            return;
        };
        let is_called = std::mem::take(&mut toplevel.is_called);
        let is_sent = toplevel.opens_on.take().is_some();

        if !is_sent || self.desktop.is_here(window) {
            return;
        }

        if is_called {
            self.bring(window);
        } else {
            self.asks_for_a_look(window);
        }
    }
}

fn length(length: u32) -> i32 {
    i32::try_from(length).unwrap_or(i32::MAX)
}
