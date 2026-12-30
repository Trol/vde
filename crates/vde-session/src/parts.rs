use std::{env, ffi::OsString, path::PathBuf};

use vde_supervisor::{Importance, Part};

use crate::{
    door::Door,
    error::{Error, Result},
};

const COMPOSITOR: &str = "vde-compositor";
const SHELL: [&str; 8] = [
    "vde-wallpaper",
    "vde-panel",
    "vde-launcher",
    "vde-clipboard",
    "vde-notifications",
    "vde-consent",
    "vde-lock",
    "vde-portal",
];

pub fn all(door: &Door) -> Result<Vec<Part>> {
    let program = env::current_exe().map_err(|source| Error::Unplaced { source })?;
    let beside = |name: &str| program.with_file_name(name);

    let compositor = Part {
        name: COMPOSITOR,
        program: beside(COMPOSITOR),
        arguments: vec!["serve".into()],
        environment: vec![
            (
                "VDE_OPEN_WHILE_THERE_IS",
                door.is_open_while_there_is().into(),
            ),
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

    Part {
        name,
        program,
        arguments: Vec::new(),
        environment: environment.into(),
        importance: Importance::Replaceable,
        stdin: None,
    }
}
