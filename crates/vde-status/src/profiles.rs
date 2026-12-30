use std::{
    iter::once,
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

use zbus::{Connection, MatchRule, Proxy, Variant, block_on, message::Type, proxy::MethodFlags};

use crate::{
    patience::Patience,
    said::{Said, taken},
    signals::Ears,
    words,
};

const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const UNASKED: MethodFlags = MethodFlags::NO_AUTO_START;
const SERVICES: [Service; 2] = [
    Service {
        name: "org.freedesktop.UPower.PowerProfiles",
        path: "/org/freedesktop/UPower/PowerProfiles",
        interface: "org.freedesktop.UPower.PowerProfiles",
    },
    Service {
        name: "net.hadess.PowerProfiles",
        path: "/net/hadess/PowerProfiles",
        interface: "net.hadess.PowerProfiles",
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Service {
    name: &'static str,
    path: &'static str,
    interface: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerProfiles {
    pub active: String,
    pub offered: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Profiles {
    asks: Sender<Ask>,
}

#[derive(Clone, Debug)]
enum Ask {
    Choose(String),
    Changed,
    Lost,
}

impl PowerProfiles {
    pub fn label_of(profile: &str) -> &str {
        match profile {
            "power-saver" => words::power_saver(),
            "balanced" => words::power_balanced(),
            "performance" => words::power_performance(),
            other => other,
        }
    }

    async fn read_on(connection: &Connection, service: Service) -> zbus::Result<Option<Self>> {
        let properties = Proxy::new(connection, service.name, service.path, PROPERTIES).await?;
        let said: Option<Said> = properties
            .call_with_flags("GetAll", UNASKED, &(service.interface,))
            .await?;
        let Some(said) = said else {
            return Ok(None);
        };
        let active: String = taken(&said, "ActiveProfile").unwrap_or_default();
        let entries: Vec<Said> = taken(&said, "Profiles").unwrap_or_default();
        let offered: Vec<String> = entries
            .iter()
            .filter_map(|entry| taken::<String>(entry, "Profile"))
            .collect();

        Ok((!offered.is_empty()).then_some(Self { active, offered }))
    }
}

impl Profiles {
    pub fn watched(told: impl Fn(Option<PowerProfiles>) -> bool + Send + 'static) -> Self {
        let (asks, waiting) = channel();
        let profiles = Self { asks: asks.clone() };

        thread::spawn(move || keep_up(&asks, &waiting, &told));
        profiles
    }

    pub fn choose(&self, profile: String) {
        let _ = self.asks.send(Ask::Choose(profile));
    }
}

async fn found_on(connection: &Connection) -> Option<(Service, PowerProfiles)> {
    for service in SERVICES {
        if let Ok(Some(profiles)) = PowerProfiles::read_on(connection, service).await {
            return Some((service, profiles));
        }
    }

    None
}

async fn choose_on(connection: &Connection, service: Service, profile: &str) -> zbus::Result<()> {
    let properties = Proxy::new(connection, service.name, service.path, PROPERTIES).await?;
    let _: Option<()> = properties
        .call_with_flags(
            "Set",
            UNASKED,
            &(service.interface, "ActiveProfile", Variant::from(profile)),
        )
        .await?;

    Ok(())
}

fn keep_up(
    asks: &Sender<Ask>,
    waiting: &Receiver<Ask>,
    told: &impl Fn(Option<PowerProfiles>) -> bool,
) {
    let mut patience = Patience::default();

    loop {
        if let Ok(connection) = block_on(Connection::system()) {
            let (asks, heard_on) = (asks.clone(), connection.clone());

            thread::spawn(move || {
                let _ = block_on(listen(&heard_on, &asks));
                let _ = asks.send(Ask::Lost);
            });

            if !follow(&connection, waiting, told, &mut patience) {
                return;
            }
        }

        if !told(None) {
            return;
        }

        thread::sleep(patience.waits());
    }
}

fn follow(
    connection: &Connection,
    waiting: &Receiver<Ask>,
    told: &impl Fn(Option<PowerProfiles>) -> bool,
    patience: &mut Patience,
) -> bool {
    let mut last: Option<Option<PowerProfiles>> = None;

    loop {
        let found = block_on(found_on(connection));
        let (service, profiles) = match found {
            Some((service, profiles)) => {
                *patience = Patience::default();
                (Some(service), Some(profiles))
            }

            None => (None, None),
        };

        if last.as_ref() != Some(&profiles) {
            last = Some(profiles.clone());

            if !told(profiles) {
                return false;
            }
        }

        let Ok(first) = waiting.recv() else {
            return false;
        };

        for ask in once(first).chain(waiting.try_iter()) {
            match ask {
                Ask::Lost => return true,
                Ask::Changed => {}

                Ask::Choose(profile) => {
                    if let Some(service) = service {
                        let _ = block_on(choose_on(connection, service, &profile));
                    }
                }
            }
        }
    }
}

async fn listen(connection: &Connection, asks: &Sender<Ask>) -> zbus::Result<()> {
    let mut rules = Vec::new();

    for service in SERVICES {
        rules.push(
            MatchRule::builder()
                .msg_type(Type::Signal)
                .interface(PROPERTIES)
                .path(service.path)
                .build()?,
        );
        rules.push(
            MatchRule::builder()
                .msg_type(Type::Signal)
                .sender("org.freedesktop.DBus")
                .member("NameOwnerChanged")
                .arg(0, service.name)
                .build()?,
        );
    }

    Ears::open(connection, rules)
        .await?
        .hear(|_| asks.send(Ask::Changed).is_ok())
        .await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, os::unix::net::UnixStream, thread};

    use parking_lot::Mutex;
    use zbus::{Connection, Guid, OwnedVariant, block_on, connection::Builder, interface};

    use super::{PowerProfiles, SERVICES, choose_on, found_on};

    struct MockProfiles {
        active: Mutex<String>,
        offered: Vec<&'static str>,
    }

    struct LegacyProfiles {
        active: Mutex<String>,
        offered: Vec<&'static str>,
    }

    #[interface(name = "org.freedesktop.UPower.PowerProfiles")]
    impl MockProfiles {
        #[zbus(property)]
        fn active_profile(&self) -> String {
            self.active.lock().clone()
        }

        #[zbus(property)]
        fn set_active_profile(&self, profile: String) {
            *self.active.lock() = profile;
        }

        #[zbus(property)]
        fn profiles(&self) -> Vec<HashMap<String, OwnedVariant>> {
            profiles_list(&self.offered)
        }
    }

    #[interface(name = "net.hadess.PowerProfiles")]
    impl LegacyProfiles {
        #[zbus(property)]
        fn active_profile(&self) -> String {
            self.active.lock().clone()
        }

        #[zbus(property)]
        fn set_active_profile(&self, profile: String) {
            *self.active.lock() = profile;
        }

        #[zbus(property)]
        fn profiles(&self) -> Vec<HashMap<String, OwnedVariant>> {
            profiles_list(&self.offered)
        }
    }

    fn profiles_list(offered: &[&str]) -> Vec<HashMap<String, OwnedVariant>> {
        offered
            .iter()
            .map(|name| {
                HashMap::from([(
                    "Profile".to_owned(),
                    OwnedVariant::try_from(zbus::Variant::from(*name)).unwrap(),
                )])
            })
            .collect()
    }

    fn connected_upower(offered: Vec<&'static str>) -> (Connection, Connection) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let server = thread::spawn(move || {
            let served = Builder::unix_stream(theirs)
                .server(Guid::generate())
                .p2p()
                .serve_at(
                    SERVICES[0].path,
                    MockProfiles {
                        active: Mutex::new("balanced".to_owned()),
                        offered,
                    },
                );

            block_on(served.build()).unwrap()
        });
        let client = block_on(Builder::unix_stream(ours).p2p().build()).unwrap();

        (client, server.join().unwrap())
    }

    fn connected_legacy(offered: Vec<&'static str>) -> (Connection, Connection) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let server = thread::spawn(move || {
            let served = Builder::unix_stream(theirs)
                .server(Guid::generate())
                .p2p()
                .serve_at(
                    SERVICES[1].path,
                    LegacyProfiles {
                        active: Mutex::new("power-saver".to_owned()),
                        offered,
                    },
                );

            block_on(served.build()).unwrap()
        });
        let client = block_on(Builder::unix_stream(ours).p2p().build()).unwrap();

        (client, server.join().unwrap())
    }

    #[test]
    fn upower_power_profiles_are_read_and_changed() {
        let (client, _server) = connected_upower(vec!["power-saver", "balanced", "performance"]);

        let (service, profiles) = block_on(found_on(&client)).unwrap();

        assert_eq!(service, SERVICES[0]);
        assert_eq!(
            profiles,
            PowerProfiles {
                active: "balanced".to_owned(),
                offered: vec![
                    "power-saver".to_owned(),
                    "balanced".to_owned(),
                    "performance".to_owned(),
                ],
            }
        );

        block_on(choose_on(&client, service, "performance")).unwrap();

        let (_, after) = block_on(found_on(&client)).unwrap();

        assert_eq!(after.active, "performance");
    }

    #[test]
    fn legacy_hadess_power_profiles_are_read_and_changed() {
        let (client, _server) = connected_legacy(vec!["power-saver", "balanced"]);

        let (service, profiles) = block_on(found_on(&client)).unwrap();

        assert_eq!(service, SERVICES[1]);
        assert_eq!(profiles.active, "power-saver");
        assert_eq!(profiles.offered, ["power-saver", "balanced"]);

        block_on(choose_on(&client, service, "balanced")).unwrap();

        let (_, after) = block_on(found_on(&client)).unwrap();

        assert_eq!(after.active, "balanced");
    }

    #[test]
    fn profile_names_are_shown_in_plain_english() {
        assert_eq!(PowerProfiles::label_of("power-saver"), "Power saver");
        assert_eq!(PowerProfiles::label_of("balanced"), "Balanced");
        assert_eq!(PowerProfiles::label_of("performance"), "Performance");
        assert_eq!(PowerProfiles::label_of("custom"), "custom");
    }
}
