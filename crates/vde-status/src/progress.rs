use std::{
    collections::HashMap,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread,
    time::Duration,
};

use zbus::{Connection, Variant, block_on};

use crate::tallies::{LAUNCHER, address_of};

const WORTH_TELLING: Duration = Duration::from_secs(1);

#[derive(Debug, Default)]
pub struct Progress {
    percent: Option<u8>,
    says: Option<Sender<u8>>,
}

impl Progress {
    pub fn is_at(&mut self, program: &'static str, percent: Option<u8>) {
        if self.percent == percent {
            return;
        }

        self.percent = percent;

        let Some(percent) = percent else {
            self.says = None;
            return;
        };

        let says = self.says.get_or_insert_with(|| {
            let (says, heard) = channel();

            thread::spawn(move || {
                if let Some(first) = once_worth_telling(&heard, WORTH_TELLING) {
                    let _ = block_on(everyone_is_told(program, first, &heard));
                }
            });
            says
        });

        let _ = says.send(percent);
    }
}

fn once_worth_telling(heard: &Receiver<u8>, patience: Duration) -> Option<u8> {
    let mut latest = heard.recv().ok()?;

    thread::sleep(patience);

    loop {
        match heard.recv_timeout(Duration::ZERO) {
            Ok(percent) => latest = percent,
            Err(RecvTimeoutError::Timeout) => return Some(latest),
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
}

async fn everyone_is_told(program: &str, first: u8, heard: &Receiver<u8>) -> zbus::Result<()> {
    let bus = Connection::session().await?;

    tell(&bus, program, Some(first)).await?;

    while let Ok(percent) = heard.recv() {
        let latest = heard.try_iter().last().unwrap_or(percent);

        tell(&bus, program, Some(latest)).await?;
    }

    tell(&bus, program, None).await
}

async fn tell(bus: &Connection, program: &str, percent: Option<u8>) -> zbus::Result<()> {
    let share = f64::from(percent.unwrap_or_default()) / 100.0;
    let said: HashMap<&str, Variant<'_>> = HashMap::from([
        ("progress", share.into()),
        ("progress-visible", percent.is_some().into()),
    ]);

    bus.emit_signal(
        None::<&str>,
        "/",
        LAUNCHER,
        "Update",
        &(address_of(program), said),
    )
    .await
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc::channel, time::Duration};

    use super::once_worth_telling;

    #[test]
    fn what_is_over_at_once_is_never_told() {
        let (says, heard) = channel();

        says.send(40).unwrap();
        drop(says);

        assert_eq!(once_worth_telling(&heard, Duration::ZERO), None);
    }

    #[test]
    fn what_takes_longer_is_told_from_where_it_is_by_then() {
        let (says, heard) = channel();

        says.send(40).unwrap();
        says.send(60).unwrap();

        assert_eq!(once_worth_telling(&heard, Duration::ZERO), Some(60));
    }
}
