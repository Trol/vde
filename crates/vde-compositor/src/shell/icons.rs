use std::{
    collections::HashMap,
    fs::File,
    io,
    os::{fd::OwnedFd, unix::fs::FileExt},
};

use vde_core::{Picture, Pixels, Size};
use vde_protocol::server::vde_icons_v1::{self, VdeIconsV1};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, backend::ClientId};

use super::{Shell, overview::SIDE_OF_AN_ICON};

type Wanted = (String, u32);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Icon {
    IsAskedFor,
    Missing,
    Found(Picture),
}

#[derive(Debug, Default)]
pub struct Icons {
    finders: Vec<VdeIconsV1>,
    known: HashMap<Wanted, Icon>,
}

impl Icons {
    fn ask(&mut self, app_id: &str, side: u32) {
        let Some(finder) = self.finders.last() else {
            return;
        };

        self.known
            .entry((app_id.to_owned(), side))
            .or_insert_with(|| {
                finder.wanted(app_id.to_owned(), side);
                Icon::IsAskedFor
            });
    }

    pub fn may_have(&self, app_id: &str) -> bool {
        !app_id.is_empty()
            && !self
                .known
                .iter()
                .any(|((known, _), icon)| known == app_id && *icon == Icon::Missing)
            && self.known.keys().any(|(known, _)| known == app_id)
    }

    pub fn of(&self, app_id: &str, side: u32) -> Option<Picture> {
        match self.known.get(&(app_id.to_owned(), side))? {
            Icon::Found(picture) => Some(picture.clone()),
            Icon::IsAskedFor | Icon::Missing => None,
        }
    }
}

impl Shell {
    pub(super) fn let_find_icons(&mut self, finder: VdeIconsV1) {
        self.icons.finders.push(finder);
        self.icons.known.retain(|_, icon| *icon != Icon::IsAskedFor);
        self.ask_for_icons();
    }

    pub(super) fn ask_for_icons(&mut self) {
        self.ask_for_icons_on_the_bars();

        if self.is_seen_from_above() {
            self.ask_for_icons_from_above();
        }
    }

    fn ask_for_icons_from_above(&mut self) {
        for screen in &self.screens {
            let side = screen.shown.scale.to_physical(SIDE_OF_AN_ICON) as u32;

            for toplevel in self
                .toplevels
                .values()
                .filter(|toplevel| !toplevel.app_id.is_empty())
            {
                self.icons.ask(&toplevel.app_id, side);
            }
        }
    }

    fn ask_for_icons_on_the_bars(&mut self) {
        let Some(thickness) = self.thickness_of_the_bars() else {
            return;
        };
        let sides: Vec<u32> = self
            .screens
            .iter()
            .map(|screen| thickness.side_of_an_icon(screen.shown.scale.factor() as f32) as u32)
            .collect();
        let titled = self
            .toplevels
            .values()
            .filter(|toplevel| toplevel.wants_a_bar && !toplevel.app_id.is_empty());

        for toplevel in titled {
            for side in &sides {
                self.icons.ask(&toplevel.app_id, *side);
            }
        }
    }

    fn knows_the_icon(&mut self, wanted: Wanted, icon: Icon) {
        if self.icons.known.insert(wanted, icon.clone()) != Some(icon) {
            self.is_stale = true;
        }
    }
}

fn read(memory: OwnedFd, side: u32, size: Size) -> io::Result<Option<Picture>> {
    const LARGEST: u32 = 512;

    let within = 1..=side.min(LARGEST) as i32;

    if !within.contains(&size.width) || !within.contains(&size.height) {
        return Ok(None);
    }

    let mut pixels = Pixels::clear(size);

    File::from(memory).read_exact_at(&mut pixels.bytes, 0)?;
    Ok(Some(pixels.into()))
}

impl Dispatch<VdeIconsV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        _: &VdeIconsV1,
        request: vde_icons_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        match request {
            vde_icons_v1::Request::Show {
                app_id,
                side,
                width,
                height,
                pixels,
            } => {
                let icon = match read(pixels, side, Size { width, height }) {
                    Ok(Some(picture)) => Icon::Found(picture),
                    Ok(None) => Icon::Missing,

                    Err(error) => {
                        tracing::warn!(
                            app_id,
                            error = &error as &dyn std::error::Error,
                            "an icon could not be read"
                        );
                        Icon::Missing
                    }
                };

                shell.knows_the_icon((app_id, side), icon);
            }

            vde_icons_v1::Request::ShowNone { app_id, side } => {
                shell.knows_the_icon((app_id, side), Icon::Missing);
            }

            vde_icons_v1::Request::Forget => {
                shell.icons.known.clear();
                shell.ask_for_icons();
            }

            _ => {}
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &VdeIconsV1, (): &()) {
        shell.icons.finders.retain(|finder| finder != raw);
    }
}
