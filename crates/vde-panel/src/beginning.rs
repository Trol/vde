use std::{env, fs::OpenOptions, path::PathBuf, thread};

use vde_programs::Beginners;
use vde_toolkit::config::FirstStart;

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
    let all = beginners.all();

    for beginner in all.iter().filter(|beginner| beginner.is_on) {
        if let Err(error) = vde_programs::begin(&beginner.entry, &environment) {
            eprintln!("vde-panel: {} did not begin: {error}", beginner.entry.name);
        }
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
