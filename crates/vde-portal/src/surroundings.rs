use std::{collections::HashMap, env, os::unix::net::UnixStream, path::PathBuf};

use zbus::{Connection, OwnedVariant};

const DISPLAY: &str = "WAYLAND_DISPLAY";
const TOLD: [&str; 8] = [
    DISPLAY,
    "DISPLAY",
    "QT_WAYLAND_RECONNECT",
    "XCURSOR_PATH",
    "XDG_CURRENT_DESKTOP",
    "XDG_DATA_DIRS",
    "XDG_SESSION_TYPE",
    "_JAVA_AWT_WM_NONREPARENTING",
];
const SYSTEMD: &str = "org.freedesktop.systemd1";
const SYSTEMD_AT: &str = "/org/freedesktop/systemd1";
const SESSION: &str = "vde-session.target";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";

pub async fn told_to_what_the_bus_starts(bus: &Connection) -> zbus::Result<()> {
    const BUS: &str = "org.freedesktop.DBus";
    const BUS_AT: &str = "/org/freedesktop/DBus";

    let ours: HashMap<&str, String> = TOLD
        .into_iter()
        .filter_map(|name| Some((name, env::var(name).ok()?)))
        .collect();
    let before = environment(bus).await.unwrap_or_default();

    if let Some(other) = display_of(&before)
        && ours.get(DISPLAY).is_some_and(|display| *display != other)
        && is_answered(&other)
    {
        eprintln!("vde-portal: {other} is another desktop on this bus and keeps what it starts");
        return Ok(());
    }

    let lines: Vec<String> = ours
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    let _ = bus
        .call_method(
            Some(SYSTEMD),
            SYSTEMD_AT,
            Some(MANAGER),
            "SetEnvironment",
            &(lines,),
        )
        .await;

    bus.call_method(
        Some(BUS),
        BUS_AT,
        Some(BUS),
        "UpdateActivationEnvironment",
        &(ours,),
    )
    .await?;

    let _ = bus
        .call_method(
            Some(SYSTEMD),
            SYSTEMD_AT,
            Some(MANAGER),
            "StartUnit",
            &(SESSION, "replace"),
        )
        .await;

    Ok(())
}

async fn environment(bus: &Connection) -> Option<Vec<String>> {
    let answer = bus
        .call_method(
            Some(SYSTEMD),
            SYSTEMD_AT,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(MANAGER, "Environment"),
        )
        .await
        .ok()?;
    let value: OwnedVariant = answer.body().deserialize().ok()?;

    Vec::<String>::try_from(value).ok()
}

fn display_of(environment: &[String]) -> Option<String> {
    environment
        .iter()
        .filter_map(|line| line.split_once('='))
        .find(|(name, _)| *name == DISPLAY)
        .map(|(_, display)| display.to_owned())
        .filter(|display| !display.is_empty())
}

fn is_answered(display: &str) -> bool {
    env::var_os("XDG_RUNTIME_DIR")
        .map(|folder| PathBuf::from(folder).join(display))
        .is_some_and(|place| UnixStream::connect(place).is_ok())
}

#[cfg(test)]
mod tests {
    use super::display_of;

    #[test]
    fn the_display_of_another_desktop_is_found_among_the_rest() {
        let environment = |display: &str| vec!["LANG=C".to_owned(), display.to_owned()];

        assert_eq!(
            display_of(&environment("WAYLAND_DISPLAY=wayland-0")).as_deref(),
            Some("wayland-0")
        );
        assert_eq!(display_of(&environment("WAYLAND_DISPLAY=")), None);
        assert_eq!(display_of(&environment("DISPLAY=:0")), None);
    }
}
