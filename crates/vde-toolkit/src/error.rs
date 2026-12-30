pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the compositor does not offer {}", missing.join(", "))]
    CompositorLacks { missing: Vec<&'static str> },
    #[error("the toolkit cannot open windows yet, so `{title}` was not shown")]
    NoWindowsYet { title: String },
    #[error(transparent)]
    Config(#[from] vde_config::Error),
    #[error(transparent)]
    Render(#[from] vde_render::Error),
    #[error(transparent)]
    Wayland(#[from] vde_wayland::Error),
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
