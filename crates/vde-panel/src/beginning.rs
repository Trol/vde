use std::{env, fs::OpenOptions, path::PathBuf, thread};

use vde_programs::{Beginners, Entry, WereOpen};
use vde_toolkit::config::{FirstStart, Settings};

pub fn begin_once() {
    let Some(began) = env::var_os("VDE_BEGAN_AT").map(PathBuf::from) else {
        return;
    };
    let is_the_first_time = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(began)
        .is_ok();

    if is_the_first_time {
        thread::spawn(begin_all);
    }
}

fn begin_all() {
    welcome();

    let Some(beginners) = Beginners::of_the_person() else {
        return;
    };
    let environment = vde_toolkit::said_to_a_new_program();
    let mut all: Vec<Entry> = beginners
        .all()
        .into_iter()
        .filter(|beginner| beginner.is_on)
        .map(|beginner| beginner.entry)
        .collect();

    for entry in what_was_open() {
        if all.iter().all(|known| known.id != entry.id) {
            all.push(entry);
        }
    }

    for entry in &all {
        if let Err(error) = vde_programs::begin(entry, &environment) {
            eprintln!("vde-panel: {} did not begin: {error}", entry.name);
        }
    }
}

fn what_was_open() -> Vec<Entry> {
    let is_wanted = Settings::load().is_ok_and(|settings| settings.windows.come_back);

    if is_wanted {
        WereOpen::last_time(&vde_programs::all())
    } else {
        Vec::new()
    }
}

fn welcome() {
    if !FirstStart::is_due() {
        return;
    }

    let Some(mut settings) = vde_programs::own("vde-settings") else {
        eprintln!("vde-panel: the first start is not shown, as vde-settings is not here");
        return;
    };

    settings.command.push_str(" --first-start");

    if let Err(error) = vde_programs::begin(&settings, &vde_toolkit::said_to_a_new_program()) {
        eprintln!("vde-panel: the first start is not shown: {error}");
    }
}
