use std::{sync::Arc, thread};

use parking_lot::Mutex;
use vde_core::Pixels;
use vde_programs::{Entry, Shelf};
use vde_toolkit::{
    config::{Settings, Watch},
    wayland::{self, IconsWanted},
};

use crate::{dress_of, programs::Programs};

pub fn are_found(shelf: Arc<Mutex<Shelf>>, programs: Programs) -> wayland::Result<()> {
    let look_else = IconsWanted::watched()?.answer(move |app_id, side| {
        let settings = Settings::load().unwrap_or_default();
        let icon = icon_name(app_id, &programs);
        let mut shelf = shelf.lock();

        found(&icon?, side, &settings, &mut shelf)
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

fn icon_name(name: &str, programs: &Programs) -> Option<String> {
    let icon_in = |all: &[Entry]| vde_programs::of_a_window(all, name)?.icon.clone();

    icon_in(&programs.known())
        .or_else(|| icon_in(&vde_programs::all()))
        .or_else(|| (!name.contains('/')).then(|| name.to_owned()))
}

fn found(icon: &str, side: u32, settings: &Settings, shelf: &mut Shelf) -> Option<Pixels> {
    let picture = shelf.icons(&dress_of(settings)).drawn(icon, side)?;

    Some((*picture).clone())
}
