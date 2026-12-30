use zbus::{Connection, MatchRule, Proxy, block_on, message::Type};

use crate::served::{Asks, NotDone, Served, Told, called, served};

const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const NAME: &str = "org.freedesktop.locale1";
const PATH: &str = "/org/freedesktop/locale1";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Region {
    pub said: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegionDeed {
    pub variable: &'static str,
    pub locale: Option<String>,
}

struct Locales;

impl Region {
    pub fn of(&self, variable: &str) -> Option<&str> {
        self.said.iter().find_map(|assignment| {
            let (name, value) = assignment.split_once('=')?;

            (name == variable && !value.is_empty()).then_some(value)
        })
    }

    pub fn with(&self, deed: &RegionDeed) -> Self {
        let others = self.said.iter().filter(|assignment| {
            assignment
                .split_once('=')
                .is_none_or(|(name, _)| name != deed.variable)
        });
        let chosen = deed
            .locale
            .as_ref()
            .map(|locale| format!("{}={locale}", deed.variable));

        Self {
            said: others.cloned().chain(chosen).collect(),
        }
    }
}

impl Served for Locales {
    type State = Region;
    type Deed = RegionDeed;

    fn heeds(&self) -> zbus::Result<Vec<MatchRule<'static>>> {
        Ok(vec![
            MatchRule::builder()
                .msg_type(Type::Signal)
                .interface(PROPERTIES)
                .path(PATH)
                .build()?,
        ])
    }

    fn read(&self, connection: &Connection) -> zbus::Result<Region> {
        block_on(read_on(connection))
    }

    fn does(&self, connection: &Connection, deed: &RegionDeed) -> Result<(), NotDone> {
        block_on(done_on(connection, deed))
    }
}

pub fn region(
    told: impl Fn(Told<Region, RegionDeed>) -> bool + Send + 'static,
) -> Asks<RegionDeed> {
    served(Locales, || block_on(Connection::system()), told)
}

async fn read_on(connection: &Connection) -> zbus::Result<Region> {
    let properties = Proxy::new(connection, NAME, PATH, PROPERTIES).await?;
    let said: zbus::OwnedVariant = properties.call("Get", &(NAME, "Locale")).await?;

    Ok(Region {
        said: said.try_into()?,
    })
}

async fn done_on(connection: &Connection, deed: &RegionDeed) -> Result<(), NotDone> {
    const INTERACTIVE: bool = true;

    let meant = read_on(connection).await?.with(deed);

    called(
        connection,
        (NAME, PATH, NAME),
        "SetLocale",
        &(meant.said, INTERACTIVE),
    )
    .await
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use parking_lot::Mutex;
    use zbus::{block_on, interface};

    use super::{PATH, Region, RegionDeed, done_on, read_on};
    use crate::served::tests::connected;

    #[derive(Clone, Default)]
    struct Made(Arc<Mutex<Vec<String>>>);

    #[interface(name = "org.freedesktop.locale1")]
    impl Made {
        #[zbus(property)]
        fn locale(&self) -> Vec<String> {
            self.0.lock().clone()
        }

        fn set_locale(&self, locale: Vec<String>, interactive: bool) {
            assert!(interactive);

            *self.0.lock() = locale;
        }
    }

    fn said(all: &[&str]) -> Vec<String> {
        all.iter().map(|one| (*one).to_owned()).collect()
    }

    #[test]
    fn one_way_of_writing_is_set_and_every_other_is_kept() {
        let made = Made(Arc::new(Mutex::new(said(&[
            "LANG=en_US.UTF-8",
            "LC_TIME=de_DE.UTF-8",
            "LC_COLLATE=C",
        ]))));
        let kept = made.0.clone();
        let (client, _server) = connected(move |server| server.serve_at(PATH, made));
        let done = |variable, locale: Option<&str>| {
            let deed = RegionDeed {
                variable,
                locale: locale.map(str::to_owned),
            };

            block_on(done_on(&client, &deed)).unwrap();
        };

        done("LC_NUMERIC", Some("pl_PL.UTF-8"));

        assert_eq!(
            *kept.lock(),
            said(&[
                "LANG=en_US.UTF-8",
                "LC_TIME=de_DE.UTF-8",
                "LC_COLLATE=C",
                "LC_NUMERIC=pl_PL.UTF-8"
            ])
        );

        done("LC_TIME", None);

        let region = block_on(read_on(&client)).unwrap();

        assert_eq!(region.of("LC_TIME"), None);
        assert_eq!(region.of("LANG"), Some("en_US.UTF-8"));
        assert_eq!(region.of("LC_NUMERIC"), Some("pl_PL.UTF-8"));
    }

    #[test]
    fn an_empty_assignment_says_nothing() {
        let region = Region {
            said: said(&["LC_PAPER=", "nonsense"]),
        };

        assert_eq!(region.of("LC_PAPER"), None);
        assert_eq!(region.of("nonsense"), None);
    }
}
