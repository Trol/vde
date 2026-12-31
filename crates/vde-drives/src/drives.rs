use std::{
    future::poll_fn,
    pin::Pin,
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::Duration,
};

use futures_core::Stream;
use zbus::{Connection, MatchRule, MessageStream, block_on, message::Type};

use crate::{
    abilities::Abilities,
    deed::{Deed, Done},
    disk::Disk,
    error::Result,
    health::Readings,
    job::Job,
    objects::{UDISKS, read},
};

#[derive(Debug)]
pub enum Told {
    All { disks: Vec<Disk>, jobs: Vec<Job> },
    Can(Abilities),
    Done(u64, Result<Done>),
    Readings(Box<Disk>, Result<Readings>),
    Lost,
}

#[derive(Clone, Debug)]
pub struct Drives {
    asks: Sender<Ask>,
}

#[derive(Debug)]
enum Ask {
    Does(u64, Box<Deed>),
    Reads(Box<Disk>),
    Changed,
    Lost,
}

impl Drives {
    pub fn watched(told: impl Fn(Told) -> bool + Send + Sync + 'static) -> Self {
        let (asks, asked) = channel();
        let drives = Self { asks: asks.clone() };

        thread::spawn(move || keep_up(&asks, &asked, &Arc::new(told)));
        drives
    }

    pub fn does(&self, number: u64, deed: Deed) {
        let _ = self.asks.send(Ask::Does(number, Box::new(deed)));
    }

    pub fn reads_the_health_of(&self, disk: &Disk) {
        let _ = self.asks.send(Ask::Reads(Box::new(disk.clone())));
    }
}

fn keep_up<T: Fn(Told) -> bool + Send + Sync + 'static>(
    asks: &Sender<Ask>,
    asked: &Receiver<Ask>,
    told: &Arc<T>,
) {
    const AGAIN_AFTER: Duration = Duration::from_secs(3);

    loop {
        if let Ok(bus) = block_on(Connection::system()) {
            let (asks, heard_on) = (asks.clone(), bus.clone());

            thread::spawn(move || {
                let _ = block_on(listen(&heard_on, &asks));
                let _ = asks.send(Ask::Lost);
            });

            if !follow(&bus, asked, told) {
                return;
            }
        }

        if !told(Told::Lost) {
            return;
        }

        thread::sleep(AGAIN_AFTER);
    }
}

fn follow<T: Fn(Told) -> bool + Send + Sync + 'static>(
    bus: &Connection,
    asked: &Receiver<Ask>,
    told: &Arc<T>,
) -> bool {
    const AT_REST: Duration = Duration::from_millis(120);

    let mut known = None;

    if let Ok(abilities) = block_on(Abilities::read(bus))
        && !told(Told::Can(abilities))
    {
        return false;
    }

    loop {
        if let Ok(objects) = block_on(read(bus)) {
            let now = (Disk::all_in(&objects), Job::all_in(&objects));

            if known.as_ref() != Some(&now) {
                let (disks, jobs) = now.clone();

                if !told(Told::All { disks, jobs }) {
                    return false;
                }

                known = Some(now);
            }
        }

        let Ok(first) = asked.recv() else {
            return false;
        };

        if matches!(first, Ask::Changed) {
            thread::sleep(AT_REST);
        }

        for ask in std::iter::once(first).chain(asked.try_iter()) {
            let (bus, told) = (bus.clone(), Arc::clone(told));

            match ask {
                Ask::Lost => return true,
                Ask::Changed => {}

                Ask::Does(number, deed) => {
                    thread::spawn(move || told(Told::Done(number, block_on(deed.done(&bus)))));
                }

                Ask::Reads(disk) => {
                    thread::spawn(move || {
                        let readings = block_on(readings_of(&bus, &disk));

                        told(Told::Readings(disk, readings))
                    });
                }
            }
        }
    }
}

async fn readings_of(bus: &Connection, disk: &Disk) -> Result<Readings> {
    match (&disk.health, &disk.drive) {
        (Some(health), Some(drive)) => Ok(health.readings(bus, drive).await?),
        _ => Ok(Readings::default()),
    }
}

async fn listen(bus: &Connection, asks: &Sender<Ask>) -> zbus::Result<()> {
    let changed = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(UDISKS)
        .build()?;
    let mut heard = MessageStream::for_match_rule(changed, bus, None).await?;

    while next(&mut heard).await {
        if asks.send(Ask::Changed).is_err() {
            return Ok(());
        }
    }

    Ok(())
}

async fn next(heard: &mut MessageStream) -> bool {
    poll_fn(|context| Pin::new(&mut *heard).poll_next(context))
        .await
        .is_some()
}
