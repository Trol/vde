use std::thread;

use zbus::{Connection, block_on, proxy};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaving {
    Sleep,
    Restart,
    TurnOff,
}

#[proxy(
    interface = "org.freedesktop.login1.Manager",
    default_service = "org.freedesktop.login1",
    default_path = "/org/freedesktop/login1"
)]
trait Manager {
    fn suspend(&self, may_ask: bool) -> zbus::Result<()>;

    fn reboot(&self, may_ask: bool) -> zbus::Result<()>;

    fn power_off(&self, may_ask: bool) -> zbus::Result<()>;

    fn can_suspend(&self) -> zbus::Result<String>;

    fn can_reboot(&self) -> zbus::Result<String>;

    fn can_power_off(&self) -> zbus::Result<String>;
}

impl Leaving {
    pub const ALL: [Self; 3] = [Self::Sleep, Self::Restart, Self::TurnOff];

    pub fn possible(told: impl FnOnce(Vec<Self>) + Send + 'static) {
        thread::spawn(move || told(block_on(allowed()).unwrap_or_default()));
    }

    pub fn begin(self, failed: impl FnOnce(String) + Send + 'static) {
        thread::spawn(move || {
            if let Err(error) = block_on(self.done()) {
                failed(error.to_string());
            }
        });
    }

    async fn done(self) -> zbus::Result<()> {
        let connection = Connection::system().await?;
        let manager = ManagerProxy::new(&connection).await?;

        match self {
            Self::Sleep => manager.suspend(true).await,
            Self::Restart => manager.reboot(true).await,
            Self::TurnOff => manager.power_off(true).await,
        }
    }
}

async fn allowed() -> zbus::Result<Vec<Leaving>> {
    let connection = Connection::system().await?;
    let manager = ManagerProxy::new(&connection).await?;
    let mut allowed = Vec::new();

    for leaving in Leaving::ALL {
        let answer = match leaving {
            Leaving::Sleep => manager.can_suspend().await,
            Leaving::Restart => manager.can_reboot().await,
            Leaving::TurnOff => manager.can_power_off().await,
        };

        if answer.is_ok_and(|answer| matches!(answer.as_str(), "yes" | "challenge")) {
            allowed.push(leaving);
        }
    }

    Ok(allowed)
}
