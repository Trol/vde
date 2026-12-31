use std::{collections::HashMap, path::Path, sync::Arc};

use parking_lot::Mutex;
use vde_status::{Drive, Drives, OfADrive};
use vde_words::{common, sized};
use zbus::{Connection, Message, Variant, block_on};

use crate::{
    error::Result,
    notification::{DEFAULT, SERVICE, SERVICE_AT, listens_to_notices},
    words,
};

#[derive(Debug)]
struct Notice {
    drive: Drive,
    token: Option<String>,
}

#[derive(Debug, Default)]
struct Held {
    known: Option<Vec<Drive>>,
    notices: HashMap<u32, Notice>,
}

struct Plugged {
    held: Mutex<Held>,
    bus: Connection,
}

pub fn told_on(bus: &Connection) -> Result<()> {
    let plugged = Arc::new(Plugged {
        held: Mutex::default(),
        bus: bus.clone(),
    });
    let hearing = Arc::clone(&plugged);

    listens_to_notices(bus, move |message| hearing.hears(message))?;
    Drives::watched(move |told| {
        plugged.sees(told);
        true
    });
    Ok(())
}

impl Held {
    fn become_known(&mut self, now: Vec<Drive>) -> (Vec<Drive>, Vec<u32>) {
        let comers = self
            .known
            .as_deref()
            .map(|before| Drive::plugged_in_since(before, &now))
            .unwrap_or_default();
        let gone: Vec<u32> = self
            .notices
            .iter()
            .filter(|(_, notice)| !now.iter().any(|drive| drive.is_one_with(&notice.drive)))
            .map(|(id, _)| *id)
            .collect();

        for id in &gone {
            self.notices.remove(id);
        }

        self.known = Some(now);
        (comers, gone)
    }

    fn says(&mut self, member: &str, id: u32, said: &str) -> Option<Notice> {
        let notice = self.notices.get_mut(&id)?;

        match (member, said) {
            ("ActivationToken", _) => {
                notice.token = Some(said.to_owned());
                None
            }

            ("ActionInvoked", DEFAULT) => self.notices.remove(&id),
            _ => None,
        }
    }
}

impl Plugged {
    fn sees(&self, told: OfADrive) {
        let now = match told {
            OfADrive::All(now) => now,

            OfADrive::Lost => {
                self.held.lock().known = None;
                return;
            }

            OfADrive::Opened(_) | OfADrive::LetGo(_) | OfADrive::Failed(_) => return,
        };
        let (comers, gone) = self.held.lock().become_known(now);

        for id in gone {
            if let Err(error) = block_on(self.withdraws(id)) {
                eprintln!("vde-portal: the notice of a drive that is gone stays: {error}");
            }
        }

        for drive in comers {
            match block_on(self.posts(&drive)) {
                Ok(id) => {
                    self.held
                        .lock()
                        .notices
                        .insert(id, Notice { drive, token: None });
                }

                Err(error) => eprintln!("vde-portal: nobody was told of a drive: {error}"),
            }
        }
    }

    async fn posts(&self, drive: &Drive) -> zbus::Result<u32> {
        const AS_USUAL: i32 = -1;

        let body = words::was_plugged_in(sized(drive.size));
        let hints = HashMap::from([
            ("transient", Variant::from(true)),
            ("sound-name", Variant::from("device-added")),
        ]);
        let actions = [DEFAULT, common::open()];

        let notice = (
            common::files(),
            0_u32,
            "drive-removable-media",
            drive.called(),
            body,
            actions.as_slice(),
            hints,
            AS_USUAL,
        );

        self.bus
            .call_method(Some(SERVICE), SERVICE_AT, Some(SERVICE), "Notify", &notice)
            .await?
            .body()
            .deserialize()
    }

    async fn withdraws(&self, id: u32) -> zbus::Result<()> {
        self.bus
            .call_method(
                Some(SERVICE),
                SERVICE_AT,
                Some(SERVICE),
                "CloseNotification",
                &id,
            )
            .await
            .map(drop)
    }

    fn hears(&self, message: &Message) {
        let header = message.header();
        let member = header.member().map_or("", |member| member.as_str());
        let Ok((id, said)) = message.body().deserialize::<(u32, String)>() else {
            return;
        };

        let pressed = self.held.lock().says(member, id, &said);

        if let Some(Notice { drive, token }) = pressed {
            opens(&drive.device, token);
        }
    }
}

fn opens(device: &Path, token: Option<String>) {
    const OPENS_THE_DRIVE: &str = "--drive";

    let environment: Vec<_> = token
        .map(|token| ("XDG_ACTIVATION_TOKEN", token))
        .into_iter()
        .collect();
    let opened = vde_programs::own("vde-files").map(|mut files| {
        files.command = files
            .command
            .replace("%f", &format!("{OPENS_THE_DRIVE} %f"));
        vde_programs::open(&files, &[device.to_owned()], &environment)
    });

    if let Some(Err(error)) = opened {
        eprintln!("vde-portal: a drive is not opened: {error}");
    }
}

#[cfg(test)]
mod tests {
    use vde_status::Drive;

    use super::{Held, Notice};
    use crate::notification::DEFAULT;

    #[test]
    fn a_stick_is_told_of_as_it_comes_and_its_notice_goes_with_it() {
        let mut held = Held::default();
        let (here, new) = (Drive::stick("/dev/sdb1", 8), Drive::stick("/dev/sdc1", 16));

        assert_eq!(held.become_known(vec![here.clone()]), (vec![], vec![]));
        assert_eq!(
            held.become_known(vec![here.clone(), new.clone()]),
            (vec![new.clone()], vec![])
        );

        held.notices.insert(
            7,
            Notice {
                drive: new,
                token: None,
            },
        );

        assert!(held.says("ActivationToken", 7, "token").is_none());
        assert_eq!(held.become_known(vec![here]), (vec![], vec![7]));
        assert!(held.says("ActionInvoked", 7, DEFAULT).is_none());
    }

    #[test]
    fn a_press_opens_the_drive_it_was_told_of_once() {
        let mut held = Held::default();

        held.notices.insert(
            7,
            Notice {
                drive: Drive::stick("/dev/sdb1", 8),
                token: None,
            },
        );

        assert!(held.says("ActivationToken", 7, "token").is_none());
        assert!(held.says("ActionInvoked", 8, DEFAULT).is_none());

        let pressed = held.says("ActionInvoked", 7, DEFAULT).unwrap();

        assert_eq!(pressed.token.as_deref(), Some("token"));
        assert_eq!(pressed.drive.device.to_str(), Some("/dev/sdb1"));
        assert!(held.says("ActionInvoked", 7, DEFAULT).is_none());
    }
}
