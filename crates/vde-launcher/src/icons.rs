use std::{sync::Arc, thread};

use parking_lot::Mutex;
use vde_core::Pixels;
use vde_programs::{Entry, Group, Shelf};
use vde_toolkit::{
    config::{Settings, Watch},
    wayland::{self, IconsWanted, KnowsPrograms},
};

use crate::{dress_of, programs::Programs};

struct Finder {
    shelf: Arc<Mutex<Shelf>>,
    programs: Programs,
}

impl KnowsPrograms for Finder {
    fn icon(&mut self, app_id: &str, side: u32) -> Option<Pixels> {
        let settings = Settings::load().unwrap_or_default();
        let icon = icon_name(app_id, &self.programs);
        let mut shelf = self.shelf.lock();

        found(&icon?, side, &settings, &mut shelf)
    }

    fn is_a_game(&self, app_id: &str) -> bool {
        in_the_programs(&self.programs, app_id, |entry| {
            (entry.group == Group::Games).then_some(())
        })
        .is_some()
    }
}

pub fn are_found(shelf: Arc<Mutex<Shelf>>, programs: Programs) -> wayland::Result<()> {
    let look_else = IconsWanted::watched()?.answer(Finder { shelf, programs });

    thread::spawn(move || {
        let Ok(watch) = Watch::new() else {
            return;
        };
        let dress = || Settings::load().ok().map(|settings| dress_of(&settings));
        let mut before = dress();

        while watch.wait().is_ok() {
            let now = dress();

            if now.is_some() && now != before {
                before = now;
                look_else.say();
            }
        }
    });

    Ok(())
}

fn icon_name(name: &str, programs: &Programs) -> Option<String> {
    in_the_programs(programs, name, |entry| entry.icon.clone())
        .or_else(|| (!name.contains('/')).then(|| name.to_owned()))
}

fn in_the_programs<T>(
    programs: &Programs,
    app_id: &str,
    told: impl Fn(&Entry) -> Option<T>,
) -> Option<T> {
    let known = programs.known();

    match vde_programs::of_a_window(&known, app_id) {
        Some(entry) => told(entry),
        None => told(vde_programs::of_a_window(&vde_programs::all(), app_id)?),
    }
}

fn found(icon: &str, side: u32, settings: &Settings, shelf: &mut Shelf) -> Option<Pixels> {
    let picture = shelf.icons(&dress_of(settings)).drawn(icon, side)?;

    Some(picture.copied())
}
