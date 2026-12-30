use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

use vde_supervisor::{Importance, Part};

use crate::{
    door::Door,
    error::{Error, Result},
    x11_door::X11Door,
};

const COMPOSITOR: &str = "vde-compositor";
const TELLS_OF_THE_LOCK: &str = "vde-portal";
const LETS_IN: &str = "vde-greeter";
const SPEAKS_X11: &str = "vde-x11";
const OPEN_WHILE: &str = "VDE_OPEN_WHILE_THERE_IS";
const SHELL: [&str; 9] = [
    "vde-secrets",
    "vde-wallpaper",
    "vde-panel",
    "vde-launcher",
    "vde-clipboard",
    "vde-notifications",
    "vde-consent",
    "vde-lock",
    TELLS_OF_THE_LOCK,
];

pub fn all(door: &Door, x11: Option<&X11Door>) -> Result<Vec<Part>> {
    let program = own_place()?;
    let beside = |name: &str| program.with_file_name(name);

    let speaks_x11 = match x11 {
        Some(door_of_x11) => Some(Part {
            stdin: Some(door_of_x11.handed_over()?),
            ..shell_part(SPEAKS_X11, beside(SPEAKS_X11), door, x11)
        }),
        None => None,
    };

    Ok(std::iter::once(compositor(&program, door)?)
        .chain(
            SHELL
                .into_iter()
                .map(|name| shell_part(name, beside(name), door, x11)),
        )
        .chain(speaks_x11)
        .collect())
}

pub fn of_the_login_screen(door: &Door) -> Result<Vec<Part>> {
    let program = own_place()?;
    let screen = Part {
        importance: Importance::Vital,
        ..shell_part(LETS_IN, program.with_file_name(LETS_IN), door, None)
    };

    Ok(vec![compositor(&program, door)?, screen])
}

fn own_place() -> Result<PathBuf> {
    env::current_exe().map_err(|source| Error::Unplaced { source })
}

fn compositor(program: &Path, door: &Door) -> Result<Part> {
    Ok(Part {
        name: COMPOSITOR,
        program: program.with_file_name(COMPOSITOR),
        arguments: vec!["serve".into()],
        environment: [
            (OPEN_WHILE, door.is_open_while_there_is().into()),
            ("VDE_WINDOWS_KEPT_AT", door.keeps_the_windows_at().into()),
        ]
        .into_iter()
        .chain(pointers_beside(program))
        .collect(),
        importance: Importance::Vital,
        stdin: Some(door.handed_over()?),
    })
}

fn shell_part(name: &'static str, program: PathBuf, door: &Door, x11: Option<&X11Door>) -> Part {
    const LOOK_UP_SETTINGS_IN: &str = "/etc/xdg";
    const LOOK_UP_DATA_IN: &str = "/usr/local/share:/usr/share";

    let looks = door.keeps_the_looks_at();
    let environment: [(&'static str, OsString); 12] = [
        ("WAYLAND_DISPLAY", door.name().into()),
        ("VDE_BEGAN_AT", door.keeps_what_began_at().into()),
        ("XDG_CURRENT_DESKTOP", "VDE".into()),
        ("QT_WAYLAND_RECONNECT", "1".into()),
        ("XDG_SESSION_TYPE", "wayland".into()),
        (
            "XDG_CONFIG_DIRS",
            before(
                "XDG_CONFIG_DIRS",
                &looks.join("config"),
                LOOK_UP_SETTINGS_IN,
            ),
        ),
        (
            "XDG_DATA_DIRS",
            before("XDG_DATA_DIRS", &looks.join("data"), LOOK_UP_DATA_IN),
        ),
        ("VDE_LOOKS_AT", looks.into()),
        (
            "QT_QPA_PLATFORMTHEME",
            unless_said("QT_QPA_PLATFORMTHEME", "kde"),
        ),
        ("PLASMA_INTEGRATION_USE_PORTAL", "1".into()),
        ("GTK_USE_PORTAL", "1".into()),
        ("_JAVA_AWT_WM_NONREPARENTING", "1".into()),
    ];

    let pointers = pointers_beside(&program);
    let of_x11 = x11.map(|x11| ("DISPLAY", x11.name().into()));
    let is_told_of_the_lock = name == TELLS_OF_THE_LOCK;
    let open_while =
        is_told_of_the_lock.then(|| (OPEN_WHILE, door.is_open_while_there_is().into()));

    Part {
        name,
        program,
        arguments: Vec::new(),
        environment: environment
            .into_iter()
            .chain(of_x11)
            .chain(pointers)
            .chain(open_while)
            .collect(),
        importance: Importance::Replaceable,
        stdin: None,
    }
}

fn pointers_beside(program: &Path) -> Option<(&'static str, OsString)> {
    const LOOK_UP: &str = "XCURSOR_PATH";

    let home = env::home_dir().unwrap_or_default().display().to_string();
    let usual =
        format!("{home}/.local/share/icons:{home}/.icons:/usr/share/icons:/usr/share/pixmaps");
    let icons = program.with_file_name("share").join("icons");

    icons
        .is_dir()
        .then(|| (LOOK_UP, before(LOOK_UP, &icons, &usual)))
}

fn unless_said(name: &str, usual: &str) -> OsString {
    env::var_os(name)
        .filter(|said| !said.is_empty())
        .unwrap_or_else(|| usual.into())
}

fn before(name: &str, first: &Path, usual: &str) -> OsString {
    let mut folders = OsString::from(first);

    folders.push(":");
    folders.push(unless_said(name, usual));
    folders
}
