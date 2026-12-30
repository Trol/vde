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
enum Measure {
    Energy { holds: f64, most: f64, flows: f64 },
    Charge { holds: f64, most: f64, flows: f64 },
    Share(f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Cell {
    measure: Measure,
    power: Power,
}

impl Battery {
    pub fn is_here() -> bool {
        Self::within(Path::new(SUPPLIES)).is_some()
    }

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

        if cells.is_empty() {
            return None;
        }

        let is = |power| cells.iter().any(|cell| cell.power == power);
        let power = if is(Power::Fills) {
            Power::Fills
        } else if is(Power::Drains) {
            Power::Drains
        } else {
            Power::Rests
        };
        let same = |part: fn(Measure) -> Option<(f64, f64, f64)>| {
            cells.iter().map(|cell| part(cell.measure)).try_fold(
                (0.0, 0.0, 0.0),
                |(holds, most, flows), one| {
                    let (one_holds, one_most, one_flows) = one?;

                    Some((holds + one_holds, most + one_most, flows + one_flows))
                },
            )
        };
        let summed = same(|measure| match measure {
            Measure::Energy { holds, most, flows } => Some((holds, most, flows)),
            _ => None,
        })
        .or_else(|| {
            same(|measure| match measure {
                Measure::Charge { holds, most, flows } => Some((holds, most, flows)),
                _ => None,
            })
        });

        match summed {
            Some((holds, most, flows)) if holds.is_finite() && most.is_finite() && most > 0.0 => {
                let share = (holds / most).clamp(0.0, 1.0);
                let goes = match power {
                    Power::Drains => holds,
                    Power::Fills => most - holds,
                    Power::Rests => 0.0,
                };
                let lasts =
                    (power != Power::Rests && flows.is_finite() && flows > 0.0 && goes >= 0.0)
                        .then(|| Duration::try_from_secs_f64((goes / flows) * 3600.0).ok())
                        .flatten();

                share.is_finite().then_some(Self {
                    share: share as f32,
                    power,
                    lasts,
                })
            }

            _ => {
                let share = cells.iter().map(Cell::share).sum::<f64>() / cells.len() as f64;

                share.is_finite().then_some(Self {
                    share: share.clamp(0.0, 1.0) as f32,
                    power,
                    lasts: None,
                })
            }
        }
    }
}

impl Cell {
    fn share(&self) -> f64 {
        match self.measure {
            Measure::Energy { holds, most, .. } | Measure::Charge { holds, most, .. } => {
                (holds / most).clamp(0.0, 1.0)
            }

            Measure::Share(share) => share.clamp(0.0, 1.0),
        }
    }

    fn read(supply: &Path) -> Option<Self> {
        let said = |name: &str| {
            fs::read_to_string(supply.join(name))
                .ok()
                .map(|said| said.trim().to_owned())
        };
        let number = |name: &str| {
            said(name)?
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite())
        };
        let positive = |name: &str| number(name).filter(|value| *value > 0.0);
        let at_least_zero = |name: &str| number(name).filter(|value| *value >= 0.0);

        if said("type")? != "Battery"
            || said("scope").is_some_and(|scope| scope == "Device")
            || number("present") == Some(0.0)
        {
            return None;
        }

        let volts = positive("voltage_now")
            .or_else(|| positive("voltage_min_design"))
            .map(|microvolts| microvolts / 1e6)
            .filter(|volts| volts.is_finite() && *volts > 0.0);
        let energy = at_least_zero("energy_now")
            .zip(positive("energy_full"))
            .map(|(holds, most)| {
                let flows = number("power_now")
                    .or_else(|| Some(number("current_now")? * volts?))
                    .map(f64::abs)
                    .filter(|flows| flows.is_finite())
                    .unwrap_or(0.0);

                Measure::Energy { holds, most, flows }
            });
        let charge = || {
            let (holds, most) = at_least_zero("charge_now").zip(positive("charge_full"))?;

            if let Some(volts) = volts {
                let (holds, most) = (holds * volts, most * volts);

                if holds.is_finite() && most.is_finite() && most > 0.0 {
                    let flows = number("power_now")
                        .or_else(|| Some(number("current_now")? * volts))
                        .map(f64::abs)
                        .filter(|flows| flows.is_finite())
                        .unwrap_or(0.0);

                    return Some(Measure::Energy { holds, most, flows });
                }
            }

            let flows = number("current_now")
                .map(f64::abs)
                .filter(|flows| flows.is_finite())
                .unwrap_or(0.0);

            Some(Measure::Charge { holds, most, flows })
        };
        let share = || {
            Some(Measure::Share(
                (number("capacity")? / 100.0).clamp(0.0, 1.0),
            ))
        };

        let measure = energy.or_else(charge).or_else(share)?;

        Some(Self {
            measure,
            power: match said("status").as_deref() {
                Some("Discharging") => Power::Drains,
                Some("Charging") => Power::Fills,
                _ => Power::Rests,
            },
        })
    }
}

pub fn has_a_lid() -> bool {
    const DEVICES: &str = "/sys/bus/acpi/devices";
    const LID: &str = "PNP0C0D";

    fs::read_dir(DEVICES).is_ok_and(|devices| {
        devices
            .flatten()
            .any(|device| device.file_name().to_string_lossy().starts_with(LID))
    })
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

    #[test]
    fn a_battery_without_voltage_still_tells_its_share_and_time_left() {
        let folder = Folder::new("no-voltage");

        folder.supply(
            "BAT0",
            &[
                ("type", "Battery"),
                ("status", "Discharging"),
                ("charge_now", "2000000"),
                ("charge_full", "4000000"),
                ("current_now", "1000000"),
            ],
        );

        assert_eq!(
            Battery::within(&folder.0),
            Some(Battery {
                share: 0.5,
                power: Power::Drains,
                lasts: Some(Duration::from_hours(2)),
            })
        );
    }

    #[test]
    fn a_zero_or_unreadable_voltage_does_not_lose_the_battery() {
        let zero = Folder::new("zero-voltage");

        zero.supply(
            "BAT0",
            &[
                ("type", "Battery"),
                ("status", "Discharging"),
                ("charge_now", "3000000"),
                ("charge_full", "4000000"),
                ("current_now", "1500000"),
                ("voltage_now", "0"),
            ],
        );

        assert_eq!(
            Battery::within(&zero.0),
            Some(Battery {
                share: 0.75,
                power: Power::Drains,
                lasts: Some(Duration::from_hours(2)),
            })
        );

        let unreadable = Folder::new("unreadable-voltage");

        unreadable.supply(
            "BAT0",
            &[
                ("type", "Battery"),
                ("status", "Charging"),
                ("charge_now", "1000000"),
                ("charge_full", "4000000"),
                ("current_now", "1500000"),
                ("voltage_now", "not-a-number"),
            ],
        );

        assert_eq!(
            Battery::within(&unreadable.0),
            Some(Battery {
                share: 0.25,
                power: Power::Fills,
                lasts: Some(Duration::from_hours(2)),
            })
        );
    }

    #[test]
    fn a_pair_of_batteries_uses_design_voltage_or_compares_by_share() {
        let with_design = Folder::new("pair-design");

        with_design.supply(
            "BAT0",
            &[
                ("type", "Battery"),
                ("status", "Not charging"),
                ("energy_now", "10000000"),
                ("energy_full", "20000000"),
                ("power_now", "0"),
            ],
        );
        with_design.supply(
            "BAT1",
            &[
                ("type", "Battery"),
                ("status", "Discharging"),
                ("charge_now", "2000000"),
                ("charge_full", "2000000"),
                ("current_now", "1500000"),
                ("voltage_now", "0"),
                ("voltage_min_design", "10000000"),
            ],
        );

        assert_eq!(
            Battery::within(&with_design.0),
            Some(Battery {
                share: 0.75,
                power: Power::Drains,
                lasts: Some(Duration::from_hours(2)),
            })
        );

        let without_voltage = Folder::new("pair-mixed");

        without_voltage.supply(
            "BAT0",
            &[
                ("type", "Battery"),
                ("status", "Not charging"),
                ("energy_now", "10000000"),
                ("energy_full", "20000000"),
                ("power_now", "0"),
            ],
        );
        without_voltage.supply(
            "BAT1",
            &[
                ("type", "Battery"),
                ("status", "Discharging"),
                ("charge_now", "4000000"),
                ("charge_full", "4000000"),
                ("current_now", "1000000"),
            ],
        );

        assert_eq!(
            Battery::within(&without_voltage.0),
            Some(Battery {
                share: 0.75,
                power: Power::Drains,
                lasts: None,
            })
        );
    }

    #[test]
    fn a_zero_charge_full_falls_to_capacity_and_bad_numbers_never_make_nan() {
        let fallback = Folder::new("zero-full");

        fallback.supply(
            "BAT0",
            &[
                ("type", "Battery"),
                ("status", "Discharging"),
                ("charge_now", "0"),
                ("charge_full", "0"),
                ("capacity", "65"),
            ],
        );

        assert_eq!(
            Battery::within(&fallback.0),
            Some(Battery {
                share: 0.65,
                power: Power::Drains,
                lasts: None,
            })
        );

        let broken = Folder::new("broken-numbers");

        broken.supply(
            "BAT0",
            &[
                ("type", "Battery"),
                ("status", "Discharging"),
                ("energy_now", "NaN"),
                ("energy_full", "inf"),
                ("charge_now", "inf"),
                ("charge_full", "NaN"),
                ("current_now", "0"),
                ("capacity", "NaN"),
            ],
        );

        assert_eq!(Battery::within(&broken.0), None);
    }
}
