use jiff::Timestamp;
use zbus::{Connection, MatchRule, Proxy, block_on, message::Type};

use crate::{
    said::{Said, taken},
    served::{Asks, NotDone, Served, Told, called, served},
};

const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const NAME: &str = "org.freedesktop.timedate1";
const PATH: &str = "/org/freedesktop/timedate1";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimeAndDate {
    pub zone: String,
    pub zones: Vec<String>,
    pub follows_the_network: bool,
    pub can_follow_the_network: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClockDeed {
    Move(String),
    Follow(bool),
    SetTo(Timestamp),
}

struct Timedate;

impl Served for Timedate {
    type State = TimeAndDate;
    type Deed = ClockDeed;

    fn heeds(&self) -> zbus::Result<Vec<MatchRule<'static>>> {
        Ok(vec![
            MatchRule::builder()
                .msg_type(Type::Signal)
                .interface(PROPERTIES)
                .path(PATH)
                .build()?,
        ])
    }

    fn read(&self, connection: &Connection) -> zbus::Result<TimeAndDate> {
        block_on(read_on(connection))
    }

    fn does(&self, connection: &Connection, deed: &ClockDeed) -> Result<(), NotDone> {
        block_on(done_on(connection, deed))
    }
}

pub fn timedate(
    told: impl Fn(Told<TimeAndDate, ClockDeed>) -> bool + Send + 'static,
) -> Asks<ClockDeed> {
    served(Timedate, || block_on(Connection::system()), told)
}

async fn read_on(connection: &Connection) -> zbus::Result<TimeAndDate> {
    let properties = Proxy::new(connection, NAME, PATH, PROPERTIES).await?;
    let said: Said = properties.call("GetAll", &(NAME,)).await?;
    let service = Proxy::new(connection, NAME, PATH, NAME).await?;
    let zones: Vec<String> = service.call("ListTimezones", &()).await.unwrap_or_default();

    Ok(TimeAndDate {
        zone: taken(&said, "Timezone").unwrap_or_default(),
        zones,
        follows_the_network: taken(&said, "NTP").unwrap_or_default(),
        can_follow_the_network: taken(&said, "CanNTP").unwrap_or_default(),
    })
}

async fn done_on(connection: &Connection, deed: &ClockDeed) -> Result<(), NotDone> {
    const INTERACTIVE: bool = true;
    const AS_IT_IS_SAID: bool = false;

    let service = (NAME, PATH, NAME);

    match deed {
        ClockDeed::Move(zone) => {
            called(
                connection,
                service,
                "SetTimezone",
                &(zone.as_str(), INTERACTIVE),
            )
            .await
        }

        ClockDeed::Follow(follows) => {
            called(connection, service, "SetNTP", &(*follows, INTERACTIVE)).await
        }

        ClockDeed::SetTo(time) => {
            called(
                connection,
                service,
                "SetTime",
                &(time.as_microsecond(), AS_IT_IS_SAID, INTERACTIVE),
            )
            .await
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{Arc, mpsc::channel},
        time::Duration,
    };

    use jiff::Timestamp;
    use parking_lot::Mutex;
    use zbus::{block_on, fdo, interface};

    use super::{ClockDeed, PATH, TimeAndDate, Timedate, read_on};
    use crate::served::{NotDone, Told, served, tests::connected};

    #[derive(Clone, Default)]
    struct Made {
        calls: Arc<Mutex<Vec<String>>>,
        zone: Arc<Mutex<String>>,
        is_refusing: bool,
    }

    #[interface(name = "org.freedesktop.timedate1")]
    impl Made {
        #[zbus(property)]
        fn timezone(&self) -> String {
            self.zone.lock().clone()
        }

        #[zbus(property, name = "NTP")]
        fn ntp(&self) -> bool {
            true
        }

        #[zbus(property, name = "CanNTP")]
        fn can_ntp(&self) -> bool {
            true
        }

        fn list_timezones(&self) -> Vec<String> {
            vec!["Europe/Warsaw".to_owned(), "Africa/Cairo".to_owned()]
        }

        fn set_timezone(&self, zone: String, interactive: bool) -> fdo::Result<()> {
            if self.is_refusing {
                return Err(fdo::Error::AccessDenied("no".to_owned()));
            }

            self.calls.lock().push(format!("zone {zone} {interactive}"));
            *self.zone.lock() = zone;
            Ok(())
        }

        #[zbus(name = "SetNTP")]
        fn set_ntp(&self, follows: bool, interactive: bool) {
            self.calls
                .lock()
                .push(format!("network {follows} {interactive}"));
        }

        fn set_time(&self, microseconds: i64, is_relative: bool, interactive: bool) {
            self.calls
                .lock()
                .push(format!("time {microseconds} {is_relative} {interactive}"));
        }
    }

    fn made(zone: &str, is_refusing: bool) -> Made {
        Made {
            zone: Arc::new(Mutex::new(zone.to_owned())),
            is_refusing,
            ..Made::default()
        }
    }

    fn heard(service: Made, deeds: Vec<ClockDeed>) -> Vec<Told<TimeAndDate, ClockDeed>> {
        const PATIENCE: Duration = Duration::from_secs(10);

        let (client, _server) = connected(move |server| server.serve_at(PATH, service));
        let (told, hears) = channel();
        let how_many = deeds.len();

        let asks = served(
            Timedate,
            move || Ok(client.clone()),
            move |heard| told.send(heard).is_ok(),
        );
        let mut all = vec![hears.recv_timeout(PATIENCE).unwrap()];

        for deed in deeds {
            asks.does(deed);
        }

        while all
            .iter()
            .filter(|heard| matches!(heard, Told::Answered(..)))
            .count()
            < how_many
            || !matches!(all.last(), Some(Told::Now(_)))
        {
            all.push(hears.recv_timeout(PATIENCE).unwrap());
        }

        all
    }

    #[test]
    fn what_the_service_says_of_the_clock_is_read() {
        let (client, _server) =
            connected(|server| server.serve_at(PATH, made("Africa/Cairo", false)));

        assert_eq!(
            block_on(read_on(&client)).unwrap(),
            TimeAndDate {
                zone: "Africa/Cairo".to_owned(),
                zones: vec!["Europe/Warsaw".to_owned(), "Africa/Cairo".to_owned()],
                follows_the_network: true,
                can_follow_the_network: true,
            }
        );
    }

    #[test]
    fn each_deed_is_asked_of_the_service_and_may_be_asked_about() {
        let service = made("Africa/Cairo", false);
        let calls = service.calls.clone();
        let time = Timestamp::from_second(1_800_000_000).unwrap();

        let told = heard(
            service,
            vec![
                ClockDeed::Move("Europe/Warsaw".to_owned()),
                ClockDeed::Follow(false),
                ClockDeed::SetTo(time),
            ],
        );

        assert_eq!(
            *calls.lock(),
            [
                "zone Europe/Warsaw true",
                "network false true",
                "time 1800000000000000 false true"
            ]
        );
        assert!(matches!(
            told.last(),
            Some(Told::Now(Some(clock))) if clock.zone == "Europe/Warsaw"
        ));
    }

    #[test]
    fn a_refusal_is_told_as_one() {
        let told = heard(
            made("Africa/Cairo", true),
            vec![ClockDeed::Move("Europe/Warsaw".to_owned())],
        );

        assert!(
            told.iter()
                .any(|heard| matches!(heard, Told::Answered(_, Err(NotDone::NotAllowed)))),
            "{told:?}"
        );
    }

    #[test]
    fn where_no_service_answers_nothing_is_known() {
        let (client, _server) = connected(|server| server.serve_at("/elsewhere", made("", false)));
        let (told, hears) = channel();

        served(
            Timedate,
            move || Ok(client.clone()),
            move |heard| told.send(heard).is_ok(),
        );

        assert!(matches!(
            hears.recv_timeout(Duration::from_secs(10)),
            Ok(Told::Now(None))
        ));
    }
}
