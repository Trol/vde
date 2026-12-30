use std::{env, ffi::OsString, path::PathBuf};

use vde_supervisor::{Importance, Part};

use crate::{
    door::Door,
    error::{Error, Result},
};

const COMPOSITOR: &str = "vde-compositor";
const TELLS_OF_THE_LOCK: &str = "vde-portal";
const OPEN_WHILE: &str = "VDE_OPEN_WHILE_THERE_IS";
const SHELL: [&str; 8] = [
    "vde-wallpaper",
    "vde-panel",
    "vde-launcher",
    "vde-clipboard",
    "vde-notifications",
    "vde-consent",
    "vde-lock",
    TELLS_OF_THE_LOCK,
];

pub fn all(door: &Door) -> Result<Vec<Part>> {
    let program = env::current_exe().map_err(|source| Error::Unplaced { source })?;
    let beside = |name: &str| program.with_file_name(name);

    let compositor = Part {
        name: COMPOSITOR,
        program: beside(COMPOSITOR),
        arguments: vec!["serve".into()],
        environment: vec![
            (OPEN_WHILE, door.is_open_while_there_is().into()),
            ("VDE_WINDOWS_KEPT_AT", door.keeps_the_windows_at().into()),
        ],
        importance: Importance::Vital,
        stdin: Some(door.handed_over()?),
    };

    Ok(std::iter::once(compositor)
        .chain(
            SHELL
                .into_iter()
                .map(|name| shell_part(name, beside(name), door)),
        )
        .collect())
}

fn shell_part(name: &'static str, program: PathBuf, door: &Door) -> Part {
    let environment: [(&'static str, OsString); 5] = [
        ("WAYLAND_DISPLAY", door.name().into()),
        ("VDE_BEGAN_AT", door.keeps_what_began_at().into()),
        ("XDG_CURRENT_DESKTOP", "VDE".into()),
        ("QT_WAYLAND_RECONNECT", "1".into()),
        ("XDG_SESSION_TYPE", "wayland".into()),
    ];

    let is_told_of_the_lock = name == TELLS_OF_THE_LOCK;
    let open_while =
        is_told_of_the_lock.then(|| (OPEN_WHILE, door.is_open_while_there_is().into()));

    Part {
        name,
        program,
        arguments: Vec::new(),
        environment: environment.into_iter().chain(open_while).collect(),
        importance: Importance::Replaceable,
        stdin: None,
    }
}
