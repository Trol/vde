use std::{
    collections::HashMap,
    sync::mpsc::{RecvTimeoutError, channel},
    thread,
    time::{Duration, Instant},
};

use zbus::{Connection, ObjectPath, OwnedObjectPath, OwnedVariant, Variant, block_on};

use crate::network::{MANAGER, MANAGER_AT, is_nothing, listen};

const SETTINGS_AT: &str = "/org/freedesktop/NetworkManager/Settings";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
const KEPT: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const OF_THE_AIR: &str = "802-11-wireless";

type Said = HashMap<String, OwnedVariant>;
type Settings = HashMap<String, Said>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lock {
    #[default]
    Open,
    Password,
    NewerPassword,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nearby {
    pub name: String,
    pub strength: u8,
    pub lock: Lock,
    pub is_joined: bool,
    ssid: Vec<u8>,
    device: OwnedObjectPath,
    point: OwnedObjectPath,
    kept: Option<OwnedObjectPath>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tunnel {
    pub name: String,
    pub is_open: bool,
    kept: OwnedObjectPath,
    active: Option<OwnedObjectPath>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Around {
    pub has_an_antenna: bool,
    pub is_on: bool,
    pub networks: Vec<Nearby>,
    pub tunnels: Vec<Tunnel>,
}

#[derive(Debug, thiserror::Error)]
pub enum NotJoined {
    #[error("The network could not be reached")]
    Refused(#[from] zbus::Error),
    #[error("{name} did not let this computer in. The password may be wrong")]
    TurnedAway { name: String },
    #[error("{name} did not answer")]
    Silent { name: String },
}

struct Kept {
    path: OwnedObjectPath,
    name: String,
    kind: String,
    ssid: Vec<u8>,
}

impl Lock {
    const fn of(flags: u32, older: u32, newer: u32) -> Self {
        const IS_PRIVATE: u32 = 0x1;
        const PASSWORD: u32 = 0x100;
        const NEWER_PASSWORD: u32 = 0x400;
        const ONLY_HIDDEN: u32 = 0x800;

        let ways = older | newer;

        if ways & PASSWORD != 0 {
            Self::Password
        } else if ways & NEWER_PASSWORD != 0 {
            Self::NewerPassword
        } else if ways & !ONLY_HIDDEN == 0 && (flags & IS_PRIVATE == 0 || ways != 0) {
            Self::Open
        } else {
            Self::Other
        }
    }

    const fn way(self) -> Option<&'static str> {
        match self {
            Self::Password => Some("wpa-psk"),
            Self::NewerPassword => Some("sae"),
            Self::Open | Self::Other => None,
        }
    }
}

impl Nearby {
    pub const fn is_known(&self) -> bool {
        self.kept.is_some()
    }

    pub fn join(
        self,
        password: Option<String>,
        ended: impl FnOnce(Result<(), NotJoined>) + Send + 'static,
    ) {
        thread::spawn(move || {
            ended(block_on(async {
                let connection = Connection::system().await?;

                self.joined_over(&connection, password.as_deref()).await
            }));
        });
    }

    pub fn leave(self) {
        thread::spawn(move || {
            block_on(async {
                Connection::system()
                    .await?
                    .call_method(Some(MANAGER), &self.device, Some(DEVICE), "Disconnect", &())
                    .await
            })
        });
    }

    pub fn forget(self) {
        thread::spawn(move || {
            block_on(async {
                if let Some(kept) = &self.kept {
                    Connection::system()
                        .await?
                        .call_method(Some(MANAGER), kept, Some(KEPT), "Delete", &())
                        .await?;
                }

                zbus::Result::Ok(())
            })
        });
    }

    async fn joined_over(
        &self,
        connection: &Connection,
        password: Option<&str>,
    ) -> Result<(), NotJoined> {
        let (active, new) = match &self.kept {
            Some(kept) if password.is_none() => {
                let active: OwnedObjectPath = connection
                    .call_method(
                        Some(MANAGER),
                        MANAGER_AT,
                        Some(MANAGER),
                        "ActivateConnection",
                        &(kept, &self.device, &self.point),
                    )
                    .await?
                    .body()
                    .deserialize()?;

                (active, None)
            }

            _ => {
                let mut settings: HashMap<&str, HashMap<&str, Variant<'_>>> = HashMap::new();

                if let (Some(way), Some(password)) = (self.lock.way(), password) {
                    settings.insert(
                        "802-11-wireless-security",
                        HashMap::from([
                            ("key-mgmt", Variant::from(way)),
                            ("psk", Variant::from(password)),
                        ]),
                    );
                }

                let (new, active): (OwnedObjectPath, OwnedObjectPath) = connection
                    .call_method(
                        Some(MANAGER),
                        MANAGER_AT,
                        Some(MANAGER),
                        "AddAndActivateConnection",
                        &(settings, &self.device, &self.point),
                    )
                    .await?
                    .body()
                    .deserialize()?;

                (active, Some(new))
            }
        };
        let done = self.awaited(connection, &active).await;

        let left_over = match (&done, &new) {
            (Err(_), Some(new)) => Some(new),
            (Ok(()), Some(_)) => self.kept.as_ref(),
            (_, None) => None,
        };

        if let Some(left_over) = left_over {
            let _ = connection
                .call_method(Some(MANAGER), left_over, Some(KEPT), "Delete", &())
                .await;
        }

        done
    }

    async fn awaited(
        &self,
        connection: &Connection,
        active: &OwnedObjectPath,
    ) -> Result<(), NotJoined> {
        const PATIENCE: Duration = Duration::from_secs(45);
        const LOOKS_EVERY: Duration = Duration::from_millis(250);
        const JOINED: u32 = 2;
        const LEAVING: u32 = 3;

        let until = Instant::now() + PATIENCE;

        while Instant::now() < until {
            let said = said_of(connection, active, ACTIVE)
                .await
                .unwrap_or_default();

            match taken::<u32>(&said, "State") {
                Some(JOINED) => return Ok(()),
                None | Some(LEAVING..) => {
                    return Err(NotJoined::TurnedAway {
                        name: self.name.clone(),
                    });
                }
                Some(_) => thread::sleep(LOOKS_EVERY),
            }
        }

        Err(NotJoined::Silent {
            name: self.name.clone(),
        })
    }
}

impl Tunnel {
    pub fn open_or_close(self) {
        thread::spawn(move || {
            block_on(async {
                let connection = Connection::system().await?;
                let nowhere = ObjectPath::try_from("/")?;

                match &self.active {
                    Some(active) => {
                        connection
                            .call_method(
                                Some(MANAGER),
                                MANAGER_AT,
                                Some(MANAGER),
                                "DeactivateConnection",
                                &(active,),
                            )
                            .await?
                    }
                    None => {
                        connection
                            .call_method(
                                Some(MANAGER),
                                MANAGER_AT,
                                Some(MANAGER),
                                "ActivateConnection",
                                &(&self.kept, &nowhere, &nowhere),
                            )
                            .await?
                    }
                };

                zbus::Result::Ok(())
            })
        });
    }
}

impl Around {
    pub fn watched(told: impl Fn(Option<Self>) -> bool + Send + 'static) {
        const LOOKS_EVERY: Duration = Duration::from_secs(12);
        const AT_REST: Duration = Duration::from_millis(250);

        thread::spawn(move || {
            let Ok(connection) = block_on(Connection::system()) else {
                told(None);
                return;
            };
            let (says, changes) = channel();
            let mut looked = None::<Instant>;

            thread::spawn(move || block_on(listen(&says)));

            loop {
                let around = block_on(Self::read(&connection)).ok();

                if !told(around) {
                    return;
                }

                if looked.is_none_or(|at| at.elapsed() >= LOOKS_EVERY) {
                    let _ = block_on(look_again(&connection));
                    looked = Some(Instant::now());
                }

                match changes.recv_timeout(LOOKS_EVERY) {
                    Ok(()) => thread::sleep(AT_REST),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }

                while changes.try_recv().is_ok() {}
            }
        });
    }

    pub fn turn(is_on: bool) {
        thread::spawn(move || {
            block_on(async {
                Connection::system()
                    .await?
                    .call_method(
                        Some(MANAGER),
                        MANAGER_AT,
                        Some(PROPERTIES),
                        "Set",
                        &(MANAGER, "WirelessEnabled", Variant::from(is_on)),
                    )
                    .await
            })
        });
    }

    async fn read(connection: &Connection) -> zbus::Result<Self> {
        let manager = said_of(connection, MANAGER_AT, MANAGER).await?;
        let kept = kept(connection).await?;
        let mut active = HashMap::new();

        for path in paths(&manager, "ActiveConnections") {
            let said = said_of(connection, &path, ACTIVE).await.unwrap_or_default();

            if let Some(kept) = taken::<OwnedObjectPath>(&said, "Connection") {
                active.insert(kept, path);
            }
        }

        let tunnels = kept
            .iter()
            .filter(|kept| matches!(kept.kind.as_str(), "vpn" | "wireguard"))
            .map(|kept| Tunnel {
                name: kept.name.clone(),
                is_open: active.contains_key(&kept.path),
                kept: kept.path.clone(),
                active: active.get(&kept.path).cloned(),
            })
            .collect();
        let mut networks: Vec<Nearby> = Vec::new();
        let antennas = antennas(connection, &manager).await;

        for device in &antennas {
            let said = said_of(connection, device, WIRELESS).await?;
            let joined = taken::<OwnedObjectPath>(&said, "ActiveAccessPoint")
                .filter(|point| !is_nothing(point));

            for point in paths(&said, "AccessPoints") {
                let Ok(told) = said_of(connection, &point, POINT).await else {
                    continue;
                };
                let is_joined = joined.as_ref() == Some(&point);

                if let Some(nearby) = nearby(&told, (device, point), is_joined, &kept) {
                    networks.push(nearby);
                }
            }
        }

        Ok(Self {
            has_an_antenna: !antennas.is_empty(),
            is_on: taken(&manager, "WirelessEnabled").unwrap_or(false),
            networks: strongest_of_each(networks),
            tunnels,
        })
    }
}

fn nearby(
    told: &Said,
    (device, point): (&OwnedObjectPath, OwnedObjectPath),
    is_joined: bool,
    kept: &[Kept],
) -> Option<Nearby> {
    let ssid: Vec<u8> = taken(told, "Ssid")?;
    let number = |key| taken::<u32>(told, key).unwrap_or(0);

    if ssid.iter().all(|byte| *byte == 0) {
        return None;
    }

    Some(Nearby {
        name: String::from_utf8_lossy(&ssid).into_owned(),
        strength: taken::<u8>(told, "Strength").unwrap_or(0).min(100),
        lock: Lock::of(number("Flags"), number("WpaFlags"), number("RsnFlags")),
        is_joined,
        device: device.clone(),
        point,
        kept: kept
            .iter()
            .find(|kept| kept.kind == OF_THE_AIR && kept.ssid == ssid)
            .map(|kept| kept.path.clone()),
        ssid,
    })
}

fn strongest_of_each(mut networks: Vec<Nearby>) -> Vec<Nearby> {
    networks.sort_by_key(|nearby| (!nearby.is_joined, u8::MAX - nearby.strength));

    let mut seen: Vec<Vec<u8>> = Vec::new();

    networks.retain(|nearby| {
        let is_new = !seen.contains(&nearby.ssid);

        if is_new {
            seen.push(nearby.ssid.clone());
        }

        is_new
    });
    networks.sort_by_key(|nearby| {
        (
            !nearby.is_joined,
            !nearby.is_known(),
            u8::MAX - nearby.strength,
        )
    });
    networks
}

async fn antennas(connection: &Connection, manager: &Said) -> Vec<OwnedObjectPath> {
    const OF_THE_AIR: u32 = 2;

    let mut antennas = Vec::new();

    for device in paths(manager, "Devices") {
        let said = said_of(connection, &device, DEVICE)
            .await
            .unwrap_or_default();

        if taken::<u32>(&said, "DeviceType") == Some(OF_THE_AIR) {
            antennas.push(device);
        }
    }

    antennas
}

async fn look_again(connection: &Connection) -> zbus::Result<()> {
    let manager = said_of(connection, MANAGER_AT, MANAGER).await?;

    for device in antennas(connection, &manager).await {
        let nothing: HashMap<&str, Variant<'_>> = HashMap::new();

        connection
            .call_method(
                Some(MANAGER),
                &device,
                Some(WIRELESS),
                "RequestScan",
                &(nothing,),
            )
            .await?;
    }

    Ok(())
}

async fn kept(connection: &Connection) -> zbus::Result<Vec<Kept>> {
    let listed: Vec<OwnedObjectPath> = connection
        .call_method(
            Some(MANAGER),
            SETTINGS_AT,
            Some(SETTINGS),
            "ListConnections",
            &(),
        )
        .await?
        .body()
        .deserialize()?;
    let mut all = Vec::new();

    for path in listed {
        let Ok(told) = connection
            .call_method(Some(MANAGER), &path, Some(KEPT), "GetSettings", &())
            .await
        else {
            continue;
        };
        let settings: Settings = told.body().deserialize()?;
        let Some(about) = settings.get("connection") else {
            continue;
        };

        all.push(Kept {
            path,
            name: taken(about, "id").unwrap_or_default(),
            kind: taken(about, "type").unwrap_or_default(),
            ssid: settings
                .get(OF_THE_AIR)
                .and_then(|air| taken(air, "ssid"))
                .unwrap_or_default(),
        });
    }

    Ok(all)
}

async fn said_of(connection: &Connection, path: &str, of: &str) -> zbus::Result<Said> {
    connection
        .call_method(Some(MANAGER), path, Some(PROPERTIES), "GetAll", &(of,))
        .await?
        .body()
        .deserialize()
}

fn taken<T: TryFrom<OwnedVariant>>(said: &Said, key: &str) -> Option<T> {
    T::try_from(said.get(key)?.clone()).ok()
}

fn paths(said: &Said, key: &str) -> Vec<OwnedObjectPath> {
    taken(said, key).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, os::unix::net::UnixStream, sync::Arc, thread};

    use parking_lot::Mutex;
    use zbus::{
        Connection, Guid, OwnedObjectPath, OwnedVariant, Variant, block_on, connection::Builder,
        interface,
    };

    use super::{Around, Lock, MANAGER_AT, NotJoined, SETTINGS_AT};

    const ANTENNA: &str = "/org/freedesktop/NetworkManager/Devices/3";
    const NEAR: &str = "/org/freedesktop/NetworkManager/AccessPoint/1";
    const FAR: &str = "/org/freedesktop/NetworkManager/AccessPoint/2";
    const OTHER: &str = "/org/freedesktop/NetworkManager/AccessPoint/3";
    const HOME: &str = "/org/freedesktop/NetworkManager/Settings/1";
    const OFFICE: &str = "/org/freedesktop/NetworkManager/Settings/2";
    const NEW: &str = "/org/freedesktop/NetworkManager/Settings/9";
    const JOINING: &str = "/org/freedesktop/NetworkManager/ActiveConnection/9";
    const WORKS: &str = "right password";

    type Settings = HashMap<String, HashMap<String, OwnedVariant>>;

    #[derive(Clone, Default)]
    struct Done(Arc<Mutex<Vec<String>>>);

    struct Manager(Done);
    struct Antenna;
    struct Air;
    struct Kept(Settings, Done);
    struct List;
    struct Active(Done);

    struct Point {
        name: &'static str,
        strength: u8,
        newer: u32,
    }

    fn path(path: &str) -> OwnedObjectPath {
        path.try_into().unwrap()
    }

    fn said(value: impl Into<Variant<'static>>) -> OwnedVariant {
        value.into().try_into().unwrap()
    }

    impl Done {
        fn add(&self, what: impl Into<String>) {
            self.0.lock().push(what.into());
        }
    }

    #[interface(name = "org.freedesktop.NetworkManager")]
    impl Manager {
        #[zbus(property)]
        fn devices(&self) -> Vec<OwnedObjectPath> {
            vec![path(ANTENNA)]
        }

        #[zbus(property)]
        fn active_connections(&self) -> Vec<OwnedObjectPath> {
            Vec::new()
        }

        #[zbus(property)]
        fn wireless_enabled(&self) -> bool {
            true
        }

        fn add_and_activate_connection(
            &self,
            settings: Settings,
            _device: OwnedObjectPath,
            _point: OwnedObjectPath,
        ) -> (OwnedObjectPath, OwnedObjectPath) {
            let password: String = settings["802-11-wireless-security"]["psk"]
                .clone()
                .try_into()
                .unwrap();

            self.0.add(password);
            (path(NEW), path(JOINING))
        }
    }

    #[interface(name = "org.freedesktop.NetworkManager.Device")]
    impl Antenna {
        #[zbus(property)]
        fn device_type(&self) -> u32 {
            2
        }
    }

    #[interface(name = "org.freedesktop.NetworkManager.Device.Wireless")]
    impl Air {
        #[zbus(property)]
        fn access_points(&self) -> Vec<OwnedObjectPath> {
            [FAR, OTHER, NEAR].map(path).to_vec()
        }

        #[zbus(property)]
        fn active_access_point(&self) -> OwnedObjectPath {
            path("/")
        }
    }

    #[interface(name = "org.freedesktop.NetworkManager.AccessPoint")]
    impl Point {
        #[zbus(property)]
        fn ssid(&self) -> Vec<u8> {
            self.name.into()
        }

        #[zbus(property)]
        fn strength(&self) -> u8 {
            self.strength
        }

        #[zbus(property)]
        fn flags(&self) -> u32 {
            u32::from(self.newer != 0)
        }

        #[zbus(property)]
        fn wpa_flags(&self) -> u32 {
            0
        }

        #[zbus(property)]
        fn rsn_flags(&self) -> u32 {
            self.newer
        }
    }

    #[interface(name = "org.freedesktop.NetworkManager.Settings")]
    impl List {
        fn list_connections(&self) -> Vec<OwnedObjectPath> {
            [HOME, OFFICE].map(path).to_vec()
        }
    }

    #[interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
    impl Kept {
        fn get_settings(&self) -> Settings {
            self.0.clone()
        }

        fn delete(&self) {
            self.1.add("deleted");
        }
    }

    #[interface(name = "org.freedesktop.NetworkManager.Connection.Active")]
    impl Active {
        #[zbus(property)]
        fn state(&self) -> u32 {
            if self.0.0.lock().last().is_some_and(|last| last == WORKS) {
                2
            } else {
                4
            }
        }
    }

    fn kept(name: &'static str, kind: &'static str) -> Settings {
        let about = HashMap::from([
            ("id".to_owned(), said(name)),
            ("type".to_owned(), said(kind)),
        ]);
        let air = HashMap::from([("ssid".to_owned(), said(name.as_bytes().to_vec()))]);

        HashMap::from([
            ("connection".to_owned(), about),
            ("802-11-wireless".to_owned(), air),
        ])
    }

    fn reached(done: &Done) -> (Connection, Connection) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let done = done.clone();
        let server = thread::spawn(move || {
            let point = |name, strength, newer| Point {
                name,
                strength,
                newer,
            };
            let served = Builder::unix_stream(theirs)
                .server(Guid::generate())
                .p2p()
                .serve_at(MANAGER_AT, Manager(done.clone()))
                .serve_at(SETTINGS_AT, List)
                .serve_at(ANTENNA, Antenna)
                .serve_at(ANTENNA, Air)
                .serve_at(NEAR, point("Home", 80, 0x100))
                .serve_at(FAR, point("Home", 20, 0x100))
                .serve_at(OTHER, point("Cafe", 90, 0))
                .serve_at(HOME, Kept(kept("Home", "802-11-wireless"), done.clone()))
                .serve_at(OFFICE, Kept(kept("Office", "wireguard"), done.clone()))
                .serve_at(NEW, Kept(Settings::new(), done.clone()))
                .serve_at(JOINING, Active(done));

            block_on(served.build()).unwrap()
        });
        let client = block_on(Builder::unix_stream(ours).p2p().build()).unwrap();

        (client, server.join().unwrap())
    }

    #[test]
    fn a_network_is_told_once_and_those_that_are_known_first() {
        let (client, _server) = reached(&Done::default());
        let around = block_on(Around::read(&client)).unwrap();
        let told: Vec<_> = around
            .networks
            .iter()
            .map(|nearby| {
                (
                    nearby.name.as_str(),
                    nearby.strength,
                    nearby.lock,
                    nearby.is_known(),
                )
            })
            .collect();

        assert!(around.has_an_antenna && around.is_on);
        assert_eq!(
            told,
            [
                ("Home", 80, Lock::Password, true),
                ("Cafe", 90, Lock::Open, false),
            ]
        );
        assert_eq!(around.tunnels.len(), 1);
        assert_eq!(around.tunnels[0].name, "Office");
    }

    #[test]
    fn a_network_that_turns_this_computer_away_is_not_kept() {
        let done = Done::default();
        let (client, _server) = reached(&done);
        let around = block_on(Around::read(&client)).unwrap();
        let home = &around.networks[0];

        let wrong = block_on(home.joined_over(&client, Some("wrong")));

        assert!(matches!(wrong, Err(NotJoined::TurnedAway { name }) if name == "Home"));
        assert_eq!(*done.0.lock(), ["wrong", "deleted"]);

        done.0.lock().clear();
        block_on(home.joined_over(&client, Some(WORKS))).unwrap();
        assert_eq!(*done.0.lock(), [WORKS, "deleted"]);
    }

    #[test]
    fn what_a_network_asks_for_is_told_by_its_flags() {
        assert_eq!(Lock::of(0, 0, 0), Lock::Open);
        assert_eq!(Lock::of(1, 0, 0), Lock::Other);
        assert_eq!(Lock::of(1, 0x100, 0x100), Lock::Password);
        assert_eq!(Lock::of(1, 0, 0x400), Lock::NewerPassword);
        assert_eq!(Lock::of(1, 0, 0x500), Lock::Password);
        assert_eq!(Lock::of(1, 0, 0x200), Lock::Other);
        assert_eq!(Lock::of(0, 0, 0x800), Lock::Open);
    }
}
