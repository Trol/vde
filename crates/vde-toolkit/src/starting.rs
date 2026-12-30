use vde_config::Settings;

pub fn said_to_a_new_program() -> Vec<(&'static str, String)> {
    let pointer = Settings::load().unwrap_or_default().pointer;
    let token = vde_wayland::token_to_come_to_the_front();

    [
        ("XDG_ACTIVATION_TOKEN", token.clone()),
        ("DESKTOP_STARTUP_ID", token),
        ("XCURSOR_THEME", Some(pointer.worn())),
        ("XCURSOR_SIZE", pointer.size.map(|size| size.to_string())),
    ]
    .into_iter()
    .filter_map(|(name, said)| Some((name, said?)))
    .collect()
}
