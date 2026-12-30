use std::{
    fs,
    path::{Path, PathBuf},
    thread,
};

use zbus::{Connection, Proxy, block_on};

use crate::uevent::Uevents;

const LIGHTS: &str = "/sys/class/backlight";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brightness {
    at: PathBuf,
    now: u32,
    most: u32,
}

impl Brightness {
    pub fn read() -> Option<Self> {
        Self::found_in(Path::new(LIGHTS))
    }

    fn found_in(lights: &Path) -> Option<Self> {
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
            let number = |name| -> Option<u32> {
                fs::read_to_string(at.join(name)).ok()?.trim().parse().ok()
            };
            let (now, most) = (number("brightness")?, number("max_brightness")?);

            (most > 0).then_some(Self { at, now, most })
        })
    }

    pub fn share(&self) -> f32 {
        self.now as f32 / self.most as f32
    }

    pub fn watched(told: impl Fn(Option<Self>) -> bool + Send + 'static) {
        thread::spawn(move || {
            let uevents = Uevents::heard();

            while told(Self::read()) {
                let waited = uevents
                    .as_ref()
                    .map(|uevents| uevents.wait_for("backlight", None));

                if !matches!(waited, Ok(Ok(()))) {
                    return;
                }
            }
        });
    }

    pub fn of(share: f32) -> Self {
        const STEPS: u32 = 100;

        Self {
            at: PathBuf::new(),
            now: (share.clamp(0.0, 1.0) * STEPS as f32).round() as u32,
            most: STEPS,
        }
    }

    pub fn raised(self, by: f32) -> Self {
        let share = self.share() + by;

        self.set_to(share)
    }

    pub fn set_to(self, share: f32) -> Self {
        const DARKEST: f32 = 0.01;

        let share = share.clamp(DARKEST, 1.0);
        let now = (share * self.most as f32).round().max(1.0) as u32;

        Self { now, ..self }
    }

    pub fn put(&self) -> zbus::Result<()> {
        let name = self.at.file_name().unwrap_or_default().to_string_lossy();

        block_on(async {
            let connection = Connection::system().await?;
            let session = Proxy::new(
                &connection,
                "org.freedesktop.login1",
                "/org/freedesktop/login1/session/auto",
                "org.freedesktop.login1.Session",
            )
            .await?;

            session
                .call("SetBrightness", &("backlight", name.as_ref(), self.now))
                .await
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::Brightness;

    #[test]
    fn a_screen_grows_brighter_in_steps_and_never_goes_out() {
        let lights = std::env::temp_dir().join(format!("vde-lights-{}", std::process::id()));

        for (name, kind, now, most) in [("a", "raw", 5, 10), ("b", "firmware", 480, 1000)] {
            let at = lights.join(name);

            fs::create_dir_all(&at).unwrap();
            fs::write(at.join("type"), kind).unwrap();
            fs::write(at.join("brightness"), format!("{now}\n")).unwrap();
            fs::write(at.join("max_brightness"), format!("{most}\n")).unwrap();
        }

        let found = Brightness::found_in(&lights).unwrap();

        fs::remove_dir_all(&lights).unwrap();

        assert_eq!((found.now, found.most), (480, 1000));
        assert_eq!(found.clone().raised(0.05).now, 530);
        assert_eq!(found.clone().raised(1.0).now, 1000);
        assert_eq!(found.raised(-1.0).now, 10);
        assert_eq!(Brightness::found_in(&lights), None);
    }
}
