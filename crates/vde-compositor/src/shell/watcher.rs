use vde_core::{Point, Rect};
use vde_protocol::server::{
    vde_window_v1::{self, State, VdeWindowV1},
    vde_windows_seen_v1::{self, VdeWindowsSeenV1},
    vde_windows_v1::VdeWindowsV1,
};
use vde_wm::WindowId;
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, Resource, backend::ClientId,
    protocol::wl_surface::WlSurface,
};

use super::{Shell, surface::SurfaceId};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Said {
    title: String,
    app_id: String,
    screen: String,
    state: State,
    is_hung: bool,
    asks_to_be_seen: bool,
}

#[derive(Debug)]
struct Known {
    window: WindowId,
    raw: VdeWindowV1,
    said: Said,
}

#[derive(Debug)]
pub struct Watcher {
    raw: VdeWindowsV1,
    known: Vec<Known>,
    kept_lit_by: Option<String>,
    films: u32,
}

impl Known {
    fn tell(&mut self, now: &Said) {
        if self.said.title != now.title {
            self.raw.title(now.title.clone());
        }

        if self.said.app_id != now.app_id {
            self.raw.app_id(now.app_id.clone());
        }

        if self.said.screen != now.screen {
            self.raw.screen(now.screen.clone());
        }

        if self.said.state != now.state {
            self.raw.state(now.state);
        }

        if self.said.is_hung != now.is_hung {
            self.raw.answers((!now.is_hung).into());
        }

        if self.said.asks_to_be_seen != now.asks_to_be_seen {
            self.raw.asks(now.asks_to_be_seen.into());
        }

        self.said = now.clone();
    }
}

impl Watcher {
    fn hears(
        &mut self,
        open: &[(WindowId, Said)],
        (kept_lit_by, films): (Option<&String>, u32),
        handle: &DisplayHandle,
    ) {
        let mut is_news = kept_lit_by != self.kept_lit_by.as_ref();

        if is_news {
            const UNNAMED: &str = "A program";

            let program = kept_lit_by.map(|program| {
                if program.is_empty() {
                    UNNAMED.to_owned()
                } else {
                    program.clone()
                }
            });

            self.raw.kept_lit(program.unwrap_or_default());
            self.kept_lit_by = kept_lit_by.cloned();
        }

        if films != self.films {
            self.raw.films(films);
            self.films = films;
            is_news = true;
        }

        let gone = self.known.extract_if(.., |known| {
            !open.iter().any(|(window, _)| *window == known.window)
        });

        for known in gone {
            known.raw.closed();
            is_news = true;
        }

        for (window, now) in open {
            match self.known.iter_mut().find(|known| known.window == *window) {
                Some(known) if known.said == *now => {}

                Some(known) => {
                    known.tell(now);
                    is_news = true;
                }

                None => {
                    if let Some(raw) = self.announced(*window, now, handle) {
                        self.known.push(Known {
                            window: *window,
                            raw,
                            said: now.clone(),
                        });
                        is_news = true;
                    }
                }
            }
        }

        if is_news {
            self.raw.done();
        }
    }

    fn announced(
        &self,
        window: WindowId,
        now: &Said,
        handle: &DisplayHandle,
    ) -> Option<VdeWindowV1> {
        let made = self
            .raw
            .client()?
            .create_resource::<VdeWindowV1, _, Shell>(handle, self.raw.version(), window)
            .ok()?;

        self.raw.window(&made);
        made.title(now.title.clone());
        made.app_id(now.app_id.clone());
        made.screen(now.screen.clone());
        made.state(now.state);

        if now.is_hung {
            made.answers(0);
        }

        if now.asks_to_be_seen {
            made.asks(1);
        }

        Some(made)
    }
}

impl Shell {
    pub(super) fn let_watch(&mut self, raw: VdeWindowsV1) {
        let mut watcher = Watcher {
            raw,
            known: Vec::new(),
            kept_lit_by: None,
            films: 0,
        };
        let open = self.said_of_the_windows();
        let beside = (self.idle.kept_lit_by.as_ref(), self.captures.films);

        watcher.hears(&open, beside, &self.handle);

        if open.is_empty() {
            watcher.raw.done();
        }

        self.watchers.push(watcher);
    }

    pub(super) fn tell_the_watchers(&mut self) {
        self.tell_the_listeners();
        self.see_the_one_that_is_typed_into();

        if self.watchers.is_empty() {
            return;
        }

        let open = self.said_of_the_windows();

        let beside = (self.idle.kept_lit_by.as_ref(), self.captures.films);

        for watcher in &mut self.watchers {
            watcher.hears(&open, beside, &self.handle);
        }
    }

    pub(super) fn wants_to_be_seen(&mut self, surface: &WlSurface) {
        let window = surface
            .data::<SurfaceId>()
            .and_then(|id| self.window_of(*id))
            .map(|window| self.desktop.head_of(window));

        if let Some(toplevel) = window.and_then(|window| self.toplevels.get_mut(&window)) {
            toplevel.asks_to_be_seen = true;
            self.tell_the_watchers();
        }
    }

    fn see_the_one_that_is_typed_into(&mut self) {
        let seen = self
            .desktop
            .focused()
            .map(|window| self.desktop.head_of(window.id));

        if let Some(toplevel) = seen.and_then(|window| self.toplevels.get_mut(&window)) {
            toplevel.asks_to_be_seen = false;
        }
    }

    pub(super) fn tell_what_is_seen(&self, to: &VdeWindowsSeenV1) {
        let focused = self.desktop.focused().map(|window| window.id);

        for window in self.desktop.lowest_first().rev() {
            let area = self.area_of_window(window);
            let Some(screen) = self.screen_below(area) else {
                continue;
            };

            let on_the_screen = screen.shown.scale.area(Rect {
                origin: Point {
                    x: area.origin.x - screen.area.origin.x,
                    y: area.origin.y - screen.area.origin.y,
                },
                ..area
            });

            to.window(
                screen.shown.name.clone(),
                on_the_screen.origin.x,
                on_the_screen.origin.y,
                on_the_screen.size.width,
                on_the_screen.size.height,
                (focused == Some(window.id)).into(),
            );
        }

        to.done();
    }

    fn said_of_the_windows(&self) -> Vec<(WindowId, Said)> {
        let focused = self
            .desktop
            .focused()
            .map(|window| self.desktop.head_of(window.id));
        let mut open: Vec<(WindowId, Said)> = self
            .toplevels
            .iter()
            .filter(|(id, _)| self.desktop.head_of(**id) == **id)
            .filter_map(|(id, toplevel)| {
                let window = self.desktop.window(*id)?;
                let screen = self.screen_below(self.area_of_window(window));
                let state = if window.is_minimized {
                    State::Minimized
                } else if focused == Some(*id) {
                    State::Active
                } else {
                    State::Behind
                };

                let is_hung = self
                    .surfaces
                    .get(&toplevel.surface)
                    .and_then(|surface| surface.raw.client())
                    .is_some_and(|client| self.pulses.is_hung(&client.id()));

                Some((
                    *id,
                    Said {
                        title: toplevel.title.clone(),
                        app_id: toplevel.app_id.clone(),
                        screen: screen.map_or_else(String::new, |screen| screen.shown.name.clone()),
                        state,
                        is_hung,
                        asks_to_be_seen: toplevel.asks_to_be_seen,
                    },
                ))
            })
            .collect();

        open.sort_by_key(|(window, _)| window.0);
        open
    }
}

impl Dispatch<VdeWindowsV1, ()> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &VdeWindowsV1,
        _: <VdeWindowsV1 as Resource>::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &VdeWindowsV1, (): &()) {
        shell.watchers.retain(|watcher| watcher.raw != *raw);
    }
}

impl Dispatch<VdeWindowsSeenV1, ()> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &VdeWindowsSeenV1,
        _: vde_windows_seen_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<VdeWindowV1, WindowId> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        _: &VdeWindowV1,
        request: vde_window_v1::Request,
        window: &WindowId,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        match request {
            vde_window_v1::Request::Activate => {
                shell.close_the_overlay();
                shell.bring(*window);
            }

            vde_window_v1::Request::Minimize => shell.minimize(*window),

            vde_window_v1::Request::Close => shell.ask_to_close(*window),
            vde_window_v1::Request::End => shell.end(*window),

            _ => {}
        }
    }
}
