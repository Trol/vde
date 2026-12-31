use std::{
    ffi::{OsStr, OsString},
    fs, io,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::{Duration, Instant},
};

use i2cdev::{core::I2CDevice, linux::LinuxI2CDevice};
use vde_edid::Edid;
use zbus::{Connection, Proxy, block_on};

use crate::{
    ddc::{self, Wire},
    uevent::Uevents,
};

const LIGHTS: &str = "/sys/class/backlight";

#[derive(Clone, Debug, PartialEq, Eq)]
enum Lamp {
    BuiltIn(PathBuf),
    OnACable(PathBuf),
    MadeUp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Light {
    pub screen: String,
    pub name: Option<String>,
    lamp: Lamp,
    now: u32,
    most: u32,
}

#[derive(Clone, Debug, Default)]
pub struct LightsShown {
    all: Vec<Light>,
    touched: Option<Instant>,
}

#[derive(Debug, PartialEq, Eq)]
struct OnACable {
    screen: String,
    name: Option<String>,
    bus: PathBuf,
}

type Told = Box<dyn Fn(&[Light]) -> bool + Send>;
type Shown = Box<dyn Fn() -> Vec<String> + Send>;

enum Asked {
    LookAtTheBuiltIn,
    Look,
    Tell(Told),
    Put(String, f32),
    Raise(f32, Box<dyn FnOnce(f32) + Send>),
}

#[derive(Clone, Debug)]
pub struct Lights(Sender<Asked>);

struct Keeper {
    shown: Shown,
    lights: Vec<Light>,
    told: Vec<Told>,
}

struct Bus(LinuxI2CDevice);

#[derive(Debug, thiserror::Error)]
enum Dark {
    #[error("logind does not let its light be changed")]
    BuiltIn {
        #[source]
        source: zbus::Error,
    },
    #[error("it does not hear over its cable")]
    OnACable {
        #[source]
        source: io::Error,
    },
}

impl Wire for Bus {
    fn says(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.0.write(bytes).map_err(io::Error::from)
    }

    fn hears(&mut self, into: &mut [u8]) -> io::Result<()> {
        self.0.read(into).map_err(io::Error::from)
    }
}

impl Bus {
    fn at(path: &Path) -> io::Result<Self> {
        const OF_ITS_SETTINGS: u16 = 0x37;

        LinuxI2CDevice::new(path, OF_ITS_SETTINGS)
            .map(Self)
            .map_err(io::Error::from)
    }
}

impl Light {
    pub fn of(screen: &str, share: f32) -> Self {
        const STEPS: u32 = 100;

        Self {
            screen: screen.to_owned(),
            name: None,
            lamp: Lamp::MadeUp,
            now: (share.clamp(0.0, 1.0) * STEPS as f32).round() as u32,
            most: STEPS,
        }
    }

    pub fn share(&self) -> f32 {
        self.now as f32 / self.most as f32
    }

    pub const fn is_built_in(&self) -> bool {
        matches!(self.lamp, Lamp::BuiltIn(_))
    }

    pub fn is_of(&self, screen: &str) -> bool {
        if self.is_built_in() {
            is_built_in(screen)
        } else {
            self.screen == screen
        }
    }

    pub fn set_to(&mut self, share: f32) {
        const DARKEST: f32 = 0.01;

        let (least, least_share) = if self.is_built_in() {
            (1, DARKEST)
        } else {
            (0, 0.0)
        };
        let share = share.clamp(least_share, 1.0);

        self.now = ((share * self.most as f32).round() as u32).max(least);
    }

    fn put(&self) -> Result<(), Dark> {
        match &self.lamp {
            Lamp::BuiltIn(at) => {
                let name = at.file_name().unwrap_or_default().to_string_lossy();

                block_on(ask_logind(&name, self.now)).map_err(|source| Dark::BuiltIn { source })
            }

            Lamp::OnACable(bus) => Bus::at(bus)
                .and_then(|mut bus| ddc::put_brightness(&mut bus, self.now as u16))
                .map_err(|source| Dark::OnACable { source }),

            Lamp::MadeUp => Ok(()),
        }
    }
}

impl LightsShown {
    pub fn all(&self) -> &[Light] {
        &self.all
    }

    pub fn become_known(&mut self, lights: Vec<Light>) {
        const STILL_IN_HAND: Duration = Duration::from_millis(400);

        let is_in_hand = self.touched.is_some_and(|at| at.elapsed() < STILL_IN_HAND);

        if !is_in_hand || lights.len() != self.all.len() {
            self.all = lights;
        }
    }

    pub fn put(&mut self, screen: &str, share: f32) {
        if let Some(light) = self.all.iter_mut().find(|light| light.screen == screen) {
            light.set_to(share);
            self.touched = Some(Instant::now());
        }
    }
}

impl OnACable {
    fn all(cards: &Path) -> Vec<Self> {
        let mut found: Vec<Self> = fs::read_dir(cards)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| Self::at(&entry.path()))
            .collect();

        found.sort_by(|first, second| first.screen.cmp(&second.screen));
        found
    }

    fn at(connector: &Path) -> Option<Self> {
        let (_, screen) = connector.file_name()?.to_str()?.split_once('-')?;
        let is_plugged_in = fs::read_to_string(connector.join("status"))
            .is_ok_and(|status| status.trim() == "connected");

        if !is_plugged_in || is_built_in(screen) {
            return None;
        }

        let bus = bus_of(connector)?;
        let name = fs::read(connector.join("edid"))
            .ok()
            .and_then(|bytes| Edid::parsed(&bytes).ok())
            .and_then(|edid| edid.name);

        Some(Self {
            screen: screen.to_owned(),
            name,
            bus: Path::new("/dev").join(bus),
        })
    }

    fn light(self) -> Option<Light> {
        let level = Bus::at(&self.bus)
            .ok()
            .and_then(|mut bus| ddc::brightness_of(&mut bus))?;

        Some(Light {
            screen: self.screen,
            name: self.name,
            lamp: Lamp::OnACable(self.bus),
            now: level.now.into(),
            most: level.most.into(),
        })
    }
}

impl Lights {
    pub fn watched(shown: impl Fn() -> Vec<String> + Send + 'static) -> Self {
        let (says, asked) = channel();

        let (of_the_built_in, of_the_plugged_in) = (says.clone(), says.clone());

        thread::spawn(move || {
            look_whenever("backlight", || {
                of_the_built_in.send(Asked::LookAtTheBuiltIn).is_ok()
            });
        });
        thread::spawn(move || {
            const UNTIL_A_SCREEN_LISTENS: Duration = Duration::from_secs(3);

            look_whenever("drm", || {
                let is_heard = of_the_plugged_in.send(Asked::Look).is_ok();

                thread::sleep(UNTIL_A_SCREEN_LISTENS);
                is_heard && of_the_plugged_in.send(Asked::Look).is_ok()
            });
        });

        let keeper = Keeper {
            shown: Box::new(shown),
            lights: Vec::new(),
            told: Vec::new(),
        };

        thread::spawn(move || keeper.keeps(&asked));

        let lights = Self(says);

        lights.look_again();
        lights
    }

    pub fn look_again(&self) {
        self.ask(Asked::Look);
    }

    pub fn tell(&self, told: impl Fn(&[Light]) -> bool + Send + 'static) {
        self.ask(Asked::Tell(Box::new(told)));
    }

    pub fn put(&self, screen: String, share: f32) {
        self.ask(Asked::Put(screen, share));
    }

    pub fn raise(&self, by: f32, told: impl FnOnce(f32) + Send + 'static) {
        self.ask(Asked::Raise(by, Box::new(told)));
    }

    fn ask(&self, asked: Asked) {
        if self.0.send(asked).is_err() {
            eprintln!("vde-status: nobody keeps the lights of the screens");
        }
    }
}

impl Keeper {
    fn keeps(mut self, asked: &Receiver<Asked>) {
        while let Ok(first) = asked.recv() {
            let (mut has_to_look, mut looks_at_the_built_in) = (false, false);
            let before = self.lights.clone();

            for asked in std::iter::once(first).chain(asked.try_iter()) {
                has_to_look |= matches!(asked, Asked::Look);
                looks_at_the_built_in |= matches!(asked, Asked::LookAtTheBuiltIn);
                self.does(asked);
            }

            let changed: Vec<Light> = self
                .lights
                .iter()
                .filter(|light| !before.contains(light))
                .cloned()
                .collect();

            if !changed.is_empty() {
                self.tells();
                put_all(&changed);
            }

            if has_to_look {
                let shown = (self.shown)();

                self.finds(built_in_light(Path::new(LIGHTS)), on_cables(&shown));
            } else if looks_at_the_built_in {
                let on_cables = self.lights.iter().filter(|light| !light.is_built_in());

                self.finds(
                    built_in_light(Path::new(LIGHTS)),
                    on_cables.cloned().collect(),
                );
            }
        }
    }

    fn does(&mut self, asked: Asked) {
        match asked {
            Asked::Look | Asked::LookAtTheBuiltIn => {}

            Asked::Tell(told) => {
                if told(&self.lights) {
                    self.told.push(told);
                }
            }

            Asked::Put(screen, share) => {
                if let Some(light) = self.lights.iter_mut().find(|light| light.screen == screen) {
                    light.set_to(share);
                }
            }

            Asked::Raise(by, told) => {
                for light in &mut self.lights {
                    light.set_to(light.share() + by);
                }

                if !self.lights.is_empty() {
                    let whole: f32 = self.lights.iter().map(Light::share).sum();

                    told(whole / self.lights.len() as f32);
                }
            }
        }
    }

    fn finds(&mut self, built_in: Option<Light>, on_cables: Vec<Light>) {
        let found: Vec<Light> = built_in.into_iter().chain(on_cables).collect();

        if self.lights != found {
            self.lights = found;
            self.tells();
        }
    }

    fn tells(&mut self) {
        self.told.retain(|told| told(&self.lights));
    }
}

pub fn is_built_in(screen: &str) -> bool {
    ["eDP", "LVDS", "DSI"]
        .iter()
        .any(|kind| screen.starts_with(kind))
}

async fn ask_logind(name: &str, now: u32) -> zbus::Result<()> {
    let connection = Connection::system().await?;
    let session = Proxy::new(
        &connection,
        "org.freedesktop.login1",
        "/org/freedesktop/login1/session/auto",
        "org.freedesktop.login1.Session",
    )
    .await?;

    session
        .call("SetBrightness", &("backlight", name, now))
        .await
}

fn put_all(lights: &[Light]) {
    thread::scope(|at_once| {
        for light in lights {
            at_once.spawn(|| {
                if let Err(error) = light.put() {
                    let why = std::error::Error::source(&error)
                        .map(ToString::to_string)
                        .unwrap_or_default();

                    eprintln!(
                        "vde-status: {} stays as bright as it was: {error}: {why}",
                        light.screen
                    );
                }
            });
        }
    });
}

fn look_whenever(subsystem: &str, look: impl Fn() -> bool) {
    let Ok(uevents) = Uevents::heard() else {
        return;
    };

    while uevents.wait_for(subsystem, None).is_ok() && look() {}
}

fn on_cables(shown: &[String]) -> Vec<Light> {
    const CARDS: &str = "/sys/class/drm";

    thread::scope(|at_once| {
        let asked: Vec<_> = OnACable::all(Path::new(CARDS))
            .into_iter()
            .filter(|screen| shown.contains(&screen.screen))
            .map(|screen| at_once.spawn(|| screen.light()))
            .collect();

        asked
            .into_iter()
            .filter_map(|asked| asked.join().ok().flatten())
            .collect()
    })
}

fn bus_of(connector: &Path) -> Option<OsString> {
    let over_display_port = fs::read_dir(connector)
        .ok()?
        .flatten()
        .map(|entry| entry.file_name())
        .find(|name| name.as_encoded_bytes().starts_with(b"i2c-"));
    let over_its_own_wires = || {
        fs::read_link(connector.join("ddc"))
            .ok()?
            .file_name()
            .map(OsStr::to_os_string)
    };

    over_display_port.or_else(over_its_own_wires)
}

fn built_in_light(lights: &Path) -> Option<Light> {
    let rank = |at: &Path| match fs::read_to_string(at.join("type"))
        .as_deref()
        .map(str::trim)
    {
        Ok("firmware") => 0,
        Ok("platform") => 1,
        _ => 2,
    };
    let mut found: Vec<PathBuf> = fs::read_dir(lights)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .collect();

    found.sort_by_cached_key(|at| (rank(at), at.clone()));

    found.into_iter().find_map(|at| {
        let number =
            |name| -> Option<u32> { fs::read_to_string(at.join(name)).ok()?.trim().parse().ok() };
        let (now, most) = (number("brightness")?, number("max_brightness")?);

        (most > 0).then(|| Light {
            screen: String::new(),
            name: None,
            lamp: Lamp::BuiltIn(at),
            now,
            most,
        })
    })
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        os::unix::fs::symlink,
        path::{Path, PathBuf},
        process,
        sync::mpsc::channel,
        time::Duration,
    };

    use super::{Asked, Keeper, Light, OnACable, built_in_light, is_built_in};

    fn scratch(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("vde-{name}-{}", process::id()));

        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_built_in_screen_grows_brighter_in_steps_and_never_goes_out() {
        let lights = scratch("lights");

        for (name, kind, now, most) in [("a", "raw", 5, 10), ("b", "firmware", 480, 1000)] {
            let at = lights.join(name);

            fs::create_dir_all(&at).unwrap();
            fs::write(at.join("type"), kind).unwrap();
            fs::write(at.join("brightness"), format!("{now}\n")).unwrap();
            fs::write(at.join("max_brightness"), format!("{most}\n")).unwrap();
        }

        let mut found = built_in_light(&lights).unwrap();

        fs::remove_dir_all(&lights).unwrap();

        assert_eq!((found.now, found.most), (480, 1000));

        assert!(is_built_in("eDP-1") && found.is_of("eDP-1") && !found.is_of("DP-1"));

        for (share, now) in [(0.53, 530), (7.0, 1000), (-1.0, 10)] {
            found.set_to(share);

            assert_eq!(found.now, now);
        }

        assert_eq!(built_in_light(&lights), None);
    }

    #[test]
    fn a_screen_on_a_cable_is_found_with_the_bus_it_is_asked_over() {
        let cards = scratch("cards");

        for (name, status, bus) in [
            ("card1-HDMI-A-2", "connected", Some("i2c-6")),
            ("card1-DP-2", "disconnected", Some("i2c-7")),
            ("card1-eDP-1", "connected", Some("i2c-3")),
            ("card1-HDMI-A-1", "connected", None),
            ("card1", "connected", Some("i2c-1")),
        ] {
            let at = cards.join(name);

            fs::create_dir_all(&at).unwrap();
            fs::write(at.join("status"), format!("{status}\n")).unwrap();

            if let Some(bus) = bus {
                symlink(Path::new("../../../").join(bus), at.join("ddc")).unwrap();
            }
        }

        fs::create_dir_all(cards.join("card1-DP-1/i2c-8")).unwrap();
        fs::write(cards.join("card1-DP-1/status"), "connected\n").unwrap();
        symlink("../../../i2c-2", cards.join("card1-DP-1/ddc")).unwrap();

        let found = OnACable::all(&cards);

        fs::remove_dir_all(&cards).unwrap();

        assert_eq!(
            found,
            [("DP-1", "/dev/i2c-8"), ("HDMI-A-2", "/dev/i2c-6")].map(|(screen, bus)| OnACable {
                screen: screen.to_owned(),
                name: None,
                bus: PathBuf::from(bus),
            })
        );
    }

    #[test]
    fn a_slider_and_the_keys_change_the_lights_and_all_who_look_are_told_once() {
        let (says, asked) = channel();
        let (tells, told) = channel();
        let (raises, raised) = channel();
        let keeper = Keeper {
            shown: Box::new(Vec::new),
            lights: vec![Light::of("DP-1", 0.5), Light::of("DP-2", 1.0)],
            told: Vec::new(),
        };

        says.send(Asked::Tell(Box::new(move |lights| {
            let shares: Vec<u32> = lights.iter().map(|light| light.now).collect();

            tells.send(shares).is_ok()
        })))
        .unwrap();

        for share in [0.6, 0.7, 0.2] {
            says.send(Asked::Put("DP-1".to_owned(), share)).unwrap();
        }

        says.send(Asked::Put("DP-9".to_owned(), 0.3)).unwrap();
        says.send(Asked::Raise(
            0.1,
            Box::new(move |share| raises.send(share).unwrap()),
        ))
        .unwrap();
        drop(says);
        keeper.keeps(&asked);

        let soon = Duration::from_secs(5);

        assert_eq!(told.recv_timeout(soon), Ok(vec![50, 100]));
        assert_eq!(told.recv_timeout(soon), Ok(vec![30, 100]));
        assert!(told.recv_timeout(soon).is_err());
        assert!((raised.recv_timeout(soon).unwrap() - 0.65).abs() < 1e-3);
    }
}
