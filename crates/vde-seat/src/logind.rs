use zbus::{OwnedFd, OwnedObjectPath, proxy};

#[proxy(
    interface = "org.freedesktop.login1.Manager",
    default_service = "org.freedesktop.login1",
    default_path = "/org/freedesktop/login1"
)]
pub(crate) trait Manager {
    fn get_session(&self, id: &str) -> zbus::Result<OwnedObjectPath>;

    fn get_seat(&self, id: &str) -> zbus::Result<OwnedObjectPath>;
}

#[proxy(
    interface = "org.freedesktop.login1.Seat",
    default_service = "org.freedesktop.login1"
)]
pub(crate) trait Seat {
    fn switch_to(&self, console: u32) -> zbus::Result<()>;
}

#[proxy(
    interface = "org.freedesktop.login1.Session",
    default_service = "org.freedesktop.login1"
)]
pub(crate) trait Session {
    fn take_control(&self, by_force: bool) -> zbus::Result<()>;

    fn release_control(&self) -> zbus::Result<()>;

    fn take_device(&self, major: u32, minor: u32) -> zbus::Result<(OwnedFd, bool)>;

    fn release_device(&self, major: u32, minor: u32) -> zbus::Result<()>;

    fn pause_device_complete(&self, major: u32, minor: u32) -> zbus::Result<()>;
}
