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

    fn can_hibernate(&self) -> zbus::Result<String>;

    fn can_reboot(&self) -> zbus::Result<String>;

    fn can_power_off(&self) -> zbus::Result<String>;
}

impl Leaving {
    pub const ALL: [Self; 3] = [Self::Sleep, Self::Restart, Self::TurnOff];

    pub fn possible(told: impl FnOnce(Vec<Self>) + Send + 'static) {
        thread::spawn(move || told(block_on(allowed()).unwrap_or_default()));
    }

    pub fn can_hibernate(told: impl FnOnce(bool) + Send + 'static) {
        thread::spawn(move || told(block_on(hibernate_allowed()).unwrap_or(false)));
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

fn is_allowed(answer: zbus::Result<String>) -> bool {
    answer.is_ok_and(|answer| matches!(answer.as_str(), "yes" | "challenge"))
}

async fn allowed() -> zbus::Result<Vec<Leaving>> {
    let connection = Connection::system().await?;

    allowed_on(&connection).await
}

async fn allowed_on(connection: &Connection) -> zbus::Result<Vec<Leaving>> {
    let manager = ManagerProxy::new(connection).await?;
    let mut allowed = Vec::new();

    for leaving in Leaving::ALL {
        let answer = match leaving {
            Leaving::Sleep => manager.can_suspend().await,
            Leaving::Restart => manager.can_reboot().await,
            Leaving::TurnOff => manager.can_power_off().await,
        };

        if is_allowed(answer) {
            allowed.push(leaving);
        }
    }

    Ok(allowed)
}

async fn hibernate_allowed() -> zbus::Result<bool> {
    let connection = Connection::system().await?;

    can_hibernate_on(&connection).await
}

async fn can_hibernate_on(connection: &Connection) -> zbus::Result<bool> {
    let manager = ManagerProxy::new(connection).await?;

    Ok(is_allowed(manager.can_hibernate().await))
}

#[cfg(test)]
mod tests {
    use std::{os::unix::net::UnixStream, thread};

    use zbus::{Connection, Guid, block_on, connection::Builder, interface};

    use super::{Leaving, allowed_on, can_hibernate_on};

    #[derive(Clone, Copy)]
    struct Told {
        suspend: &'static str,
        hibernate: &'static str,
        reboot: &'static str,
        power_off: &'static str,
    }

    #[interface(name = "org.freedesktop.login1.Manager")]
    impl Told {
        fn can_suspend(&self) -> String {
            self.suspend.to_owned()
        }

        fn can_hibernate(&self) -> String {
            self.hibernate.to_owned()
        }

        fn can_reboot(&self) -> String {
            self.reboot.to_owned()
        }

        fn can_power_off(&self) -> String {
            self.power_off.to_owned()
        }
    }

    fn connected(told: Told) -> (Connection, Connection) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let server = thread::spawn(move || {
            let served = Builder::unix_stream(theirs)
                .server(Guid::generate())
                .p2p()
                .serve_at("/org/freedesktop/login1", told);

            block_on(served.build()).unwrap()
        });
        let client = block_on(Builder::unix_stream(ours).p2p().build()).unwrap();

        (client, server.join().unwrap())
    }

    #[test]
    fn logind_tells_which_ways_of_leaving_and_hibernation_are_allowed() {
        let (client, _server) = connected(Told {
            suspend: "yes",
            hibernate: "challenge",
            reboot: "no",
            power_off: "na",
        });

        assert_eq!(block_on(allowed_on(&client)).unwrap(), [Leaving::Sleep]);
        assert!(block_on(can_hibernate_on(&client)).unwrap());

        let (client, _server) = connected(Told {
            suspend: "no",
            hibernate: "no",
            reboot: "yes",
            power_off: "yes",
        });

        assert_eq!(
            block_on(allowed_on(&client)).unwrap(),
            [Leaving::Restart, Leaving::TurnOff]
        );
        assert!(!block_on(can_hibernate_on(&client)).unwrap());
    }
}
