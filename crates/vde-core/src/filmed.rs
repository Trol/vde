use std::{env, path::PathBuf};

pub fn door_of_the_film() -> Option<PathBuf> {
    let folder = env::var_os("XDG_RUNTIME_DIR").filter(|folder| !folder.is_empty())?;
    let display = env::var("WAYLAND_DISPLAY").unwrap_or_default();

    Some(PathBuf::from(folder).join(format!("vde-film-{}", display.replace('/', "-"))))
}
