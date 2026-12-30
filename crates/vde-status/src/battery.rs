use std::{fs, path::Path, thread, time::Duration};

use crate::uevent::Uevents;

const SUPPLIES: &str = "/sys/class/power_supply";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    Drains,
    Fills,
    Rests,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    pub share: f32,
    pub power: Power,
    pub lasts: Option<Duration>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Cell {
    holds: f64,
    most: f64,
    flows: f64,
    power: Power,
}

impl Battery {
    pub fn watched(told: impl Fn(Option<Self>) -> bool + Send + 'static) {
        const LOOKS_AGAIN: Duration = Duration::from_secs(60);

        thread::spawn(move || {
            let uevents = Uevents::heard();

            loop {
                let battery = Self::within(Path::new(SUPPLIES));

                if !told(battery) {
                    return;
                }

                let waited = match &uevents {
                    Ok(uevents) => {
                        uevents.wait_for("power_supply", battery.is_some().then_some(LOOKS_AGAIN))
                    }

                    Err(errno) => Err(*errno),
                };

                if waited.is_err() {
                    thread::sleep(LOOKS_AGAIN);
                }
            }
        });
    }

    fn within(folder: &Path) -> Option<Self> {
        let cells: Vec<Cell> = fs::read_dir(folder)
            .ok()?
            .flatten()
            .filter_map(|supply| Cell::read(&supply.path()))
            .collect();
        let sum = |of: fn(&Cell) -> f64| cells.iter().map(of).sum::<f64>();

        let (holds, most) = (sum(|cell| cell.holds), sum(|cell| cell.most));
        let is = |power| cells.iter().any(|cell| cell.power == power);
        let power = if is(Power::Fills) {
            Power::Fills
        } else if is(Power::Drains) {
            Power::Drains
        } else {
            Power::Rests
        };

        let goes = match power {
            Power::Drains => holds,
            Power::Fills => most - holds,
            Power::Rests => 0.0,
        };
        let hours = goes / sum(|cell| cell.flows);

        (most > 0.0).then(|| Self {
            share: (holds / most).clamp(0.0, 1.0) as f32,
            power,
            lasts: (power != Power::Rests)
                .then(|| Duration::try_from_secs_f64(hours * 3600.0).ok())
                .flatten(),
        })
    }
}

impl Cell {
    fn read(supply: &Path) -> Option<Self> {
        let said = |name: &str| {
            fs::read_to_string(supply.join(name))
                .ok()
                .map(|said| said.trim().to_owned())
        };
        let number = |name: &str| said(name)?.parse::<f64>().ok();

        if said("type")? != "Battery"
            || said("scope").is_some_and(|scope| scope == "Device")
            || number("present") == Some(0.0)
        {
            return None;
        }

        let volts = number("voltage_now").map_or(1.0, |microvolts| microvolts / 1e6);
        let (holds, most) = number("energy_now")
            .zip(number("energy_full"))
            .or_else(|| {
                let (holds, most) = number("charge_now").zip(number("charge_full"))?;

                Some((holds * volts, most * volts))
            })
            .or_else(|| Some((number("capacity")?, 100.0)))?;
        let flows = number("power_now")
            .or_else(|| Some(number("current_now")? * volts))
            .unwrap_or(0.0)
            .abs();

        Some(Self {
            holds,
            most,
            flows,
            power: match said("status").as_deref() {
                Some("Discharging") => Power::Drains,
                Some("Charging") => Power::Fills,
                _ => Power::Rests,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        path::{Path, PathBuf},
        process,
        time::Duration,
    };

    use super::{Battery, Power};

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = env::temp_dir().join(format!("vde-status-{name}-{}", process::id()));

            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn supply(&self, name: &str, said: &[(&str, &str)]) {
            let supply = self.0.join(name);

            fs::create_dir_all(&supply).unwrap();

            for (name, text) in said {
                fs::write(supply.join(name), format!("{text}\n")).unwrap();
            }
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn two_batteries_are_told_as_one_and_that_of_a_mouse_is_not_told() {
        let folder = Folder::new("two");

        folder.supply("AC", &[("type", "Mains"), ("online", "0")]);
        folder.supply(
            "BAT0",
            &[
                ("type", "Battery"),
                ("status", "Not charging"),
                ("energy_now", "10000000"),
                ("energy_full", "20000000"),
                ("power_now", "0"),
            ],
        );
        folder.supply(
            "BAT1",
            &[
                ("type", "Battery"),
                ("status", "Discharging"),
                ("energy_now", "20000000"),
                ("energy_full", "20000000"),
                ("power_now", "15000000"),
            ],
        );
        folder.supply(
            "mouse",
            &[
                ("type", "Battery"),
                ("scope", "Device"),
                ("status", "Discharging"),
                ("capacity", "5"),
            ],
        );

        assert_eq!(
            Battery::within(&folder.0),
            Some(Battery {
                share: 0.75,
                power: Power::Drains,
                lasts: Some(Duration::from_hours(2)),
            })
        );
    }

    #[test]
    fn a_battery_that_counts_its_charge_tells_when_it_is_full() {
        let folder = Folder::new("charge");

        folder.supply(
            "BAT0",
            &[
                ("type", "Battery"),
                ("status", "Charging"),
                ("charge_now", "1000000"),
                ("charge_full", "4000000"),
                ("current_now", "1500000"),
                ("voltage_now", "12000000"),
            ],
        );

        assert_eq!(
            Battery::within(&folder.0),
            Some(Battery {
                share: 0.25,
                power: Power::Fills,
                lasts: Some(Duration::from_hours(2)),
            })
        );
    }

    #[test]
    fn a_battery_that_tells_only_its_share_and_a_machine_without_one_are_both_known() {
        let folder = Folder::new("share");

        assert_eq!(Battery::within(&folder.0), None);
        assert_eq!(Battery::within(Path::new("/nowhere/at/all")), None);

        folder.supply(
            "BAT0",
            &[
                ("type", "Battery"),
                ("status", "Discharging"),
                ("capacity", "42"),
            ],
        );

        assert_eq!(
            Battery::within(&folder.0),
            Some(Battery {
                share: 0.42,
                power: Power::Drains,
                lasts: None,
            })
        );
    }
}
