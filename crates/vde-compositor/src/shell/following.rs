use std::time::Duration;

use vde_config::Typing;
use vde_wm::WindowId;

use super::Shell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    TakesTheKeys,
    ComesForward,
}

#[derive(Clone, Copy, Debug)]
struct Rest {
    window: WindowId,
    had_the_keys: Option<WindowId>,
    since: Duration,
    next: Next,
}

#[derive(Debug, Default)]
pub struct Following {
    typing: Typing,
    comes_forward: bool,
    rest: Option<Rest>,
}

impl Rest {
    fn due(self) -> Duration {
        const BEFORE_THE_KEYS: Duration = Duration::from_millis(120);
        const BEFORE_IT_COMES_FORWARD: Duration = Duration::from_millis(500);

        self.since
            + match self.next {
                Next::TakesTheKeys => BEFORE_THE_KEYS,
                Next::ComesForward => BEFORE_IT_COMES_FORWARD,
            }
    }
}

impl Shell {
    pub fn is_typed_into_by(&mut self, typing: Typing, comes_forward: bool) {
        if (self.following.typing, self.following.comes_forward) == (typing, comes_forward) {
            return;
        }

        self.following = Following {
            typing,
            comes_forward,
            rest: None,
        };
    }

    pub(super) fn the_pointer_was_moved(&mut self) {
        self.look_whether_the_pointer_is_shaken();
        self.look_at_the_corners();

        let window = self
            .seat
            .pointed_at
            .filter(|_| self.may_follow_the_pointer())
            .and_then(|surface| self.window_of(surface));

        self.following.rest = window.map(|window| Rest {
            window,
            had_the_keys: self.window_with_the_keys(),
            since: self.now,
            next: Next::TakesTheKeys,
        });
    }

    pub(super) fn stop_following_the_pointer(&mut self) {
        self.following.rest = None;
    }

    pub(super) fn follows_the_pointer_at(&self) -> Option<Duration> {
        self.following.rest.map(Rest::due)
    }

    pub(super) fn follow_the_pointer_once_it_rested(&mut self) {
        let Some(rest) = self.following.rest.take_if(|rest| rest.due() <= self.now) else {
            return;
        };
        let is_still_so = self.may_follow_the_pointer()
            && self.window_below_the_pointer() == Some(rest.window)
            && self.window_with_the_keys() == rest.had_the_keys;

        if !is_still_so {
            return;
        }

        match rest.next {
            Next::TakesTheKeys => {
                self.turn_to(rest.window);

                if self.following.comes_forward {
                    self.following.rest = Some(Rest {
                        had_the_keys: self.window_with_the_keys(),
                        next: Next::ComesForward,
                        ..rest
                    });
                }
            }

            Next::ComesForward => self.bring(rest.window),
        }
    }

    fn may_follow_the_pointer(&self) -> bool {
        self.following.typing == Typing::Follows
            && !self.seat.is_pressed()
            && self.seat.grab.is_none()
            && !self.is_dragging()
            && !self.is_asleep()
            && !self.is_locked()
            && !self.is_the_pointer_locked()
            && self.menu().is_none()
            && self.overlay().is_none()
            && self.switching.is_none()
            && !self.is_seen_from_above()
    }

    pub(super) fn window_below_the_pointer(&self) -> Option<WindowId> {
        let placed = self.below(self.seat.place()?)?;

        self.window_of(placed.surface)
    }

    fn window_with_the_keys(&self) -> Option<WindowId> {
        self.desktop.focused().map(|window| window.id)
    }

    fn turn_to(&mut self, window: WindowId) {
        let before = self.window_with_the_keys();

        self.desktop.turns_to(window);

        if self.window_with_the_keys() != before {
            self.is_stale = true;
            self.tell_windows();
        }
    }
}
