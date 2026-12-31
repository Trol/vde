use zbus::{Connection, OwnedVariant};

use crate::{
    error::Result,
    objects::{MANAGER, MANAGER_AT, UDISKS},
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Abilities {
    pub formats: Vec<Format>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Format {
    pub name: String,
    pub is_missing: Option<String>,
    pub grows: Resizes,
    pub shrinks: Resizes,
    pub is_checked: bool,
    pub is_mended: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Resizes {
    #[default]
    Never,
    WhileClosed,
    Always,
}

impl Abilities {
    pub fn of(&self, format: &str) -> Option<&Format> {
        self.formats.iter().find(|known| known.name == format)
    }

    pub(crate) async fn read(bus: &Connection) -> Result<Self> {
        let answer = bus
            .call_method(
                Some(UDISKS),
                MANAGER_AT,
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(MANAGER, "SupportedFilesystems"),
            )
            .await?;
        let names: OwnedVariant = answer.body().deserialize()?;
        let names = Vec::<String>::try_from(names).unwrap_or_default();
        let mut formats = Vec::new();

        for name in names {
            formats.push(Format::read(bus, name).await?);
        }

        Ok(Self { formats })
    }
}

impl Format {
    async fn read(bus: &Connection, name: String) -> Result<Self> {
        const SHRINKS_CLOSED: u64 = 1 << 1;
        const GROWS_CLOSED: u64 = 1 << 2;
        const SHRINKS_OPEN: u64 = 1 << 3;
        const GROWS_OPEN: u64 = 1 << 4;

        let (can_be_made, missing): (bool, String) = asked(bus, "CanFormat", &name)
            .await?
            .unwrap_or((false, String::new()));
        let (is_resized, ways, _): (bool, u64, String) =
            asked(bus, "CanResize", &name).await?.unwrap_or_default();

        let is_checked = asked::<(bool, String)>(bus, "CanCheck", &name).await?;
        let is_mended = asked::<(bool, String)>(bus, "CanRepair", &name).await?;

        let resizes = |closed: u64, open: u64| match (is_resized, ways) {
            (true, ways) if ways & open != 0 => Resizes::Always,
            (true, ways) if ways & closed != 0 => Resizes::WhileClosed,
            _ => Resizes::Never,
        };

        Ok(Self {
            is_missing: (!can_be_made).then_some(missing),
            grows: resizes(GROWS_CLOSED, GROWS_OPEN),
            shrinks: resizes(SHRINKS_CLOSED, SHRINKS_OPEN),
            is_checked: is_checked.is_some_and(|(can, _)| can),
            is_mended: is_mended.is_some_and(|(can, _)| can),
            name,
        })
    }
}

async fn asked<T>(bus: &Connection, method: &str, format: &str) -> Result<Option<T>>
where
    T: serde::de::DeserializeOwned + zbus::Type,
{
    let answer = bus
        .call_method(Some(UDISKS), MANAGER_AT, Some(MANAGER), method, &format)
        .await;

    match answer {
        Ok(answer) => Ok(answer.body().deserialize::<(T,)>().ok().map(|(told,)| told)),
        Err(zbus::Error::MethodError(..)) => Ok(None),
        Err(error) => Err(error.into()),
    }
}
