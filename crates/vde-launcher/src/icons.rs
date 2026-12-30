use std::{sync::Arc, thread};

use parking_lot::Mutex;
use vde_core::Pixels;
use vde_programs::Shelf;
use vde_toolkit::{
    config::{Settings, Watch},
    wayland::{self, IconsWanted},
};

use crate::dress_of;

pub fn are_found(shelf: Arc<Mutex<Shelf>>) -> wayland::Result<()> {
    let look_else = IconsWanted::watched()?.answer(move |app_id, side| {
        let settings = Settings::load().unwrap_or_default();
        let mut shelf = shelf.lock();

        found(app_id, side, &settings, &mut shelf)
    });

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

fn found(name: &str, side: u32, settings: &Settings, shelf: &mut Shelf) -> Option<Pixels> {
    let programs = vde_programs::all();
    let icon = vde_programs::of_a_window(&programs, name)
        .and_then(|entry| entry.icon.as_deref())
        .or_else(|| (!name.contains('/')).then_some(name))?;
    let picture = shelf.icons(&dress_of(settings)).drawn(icon, side)?;

    Some((*picture).clone())
}
