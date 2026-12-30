use std::{collections::HashMap, future::poll_fn, pin::Pin};

use futures_core::Stream;
use serde::{Serialize, de::DeserializeOwned};
use vde_core::Secret;
use vde_vault::{Bytes, Offer, Sealing};
use zbus::{
    Connection, DynamicType, MatchRule, Message, MessageStream, OwnedObjectPath, OwnedVariant,
    Type, Variant, block_on, message::Type as Kind,
};

use crate::{
    error::{Error, KeyringError},
    listed::Login,
    words,
};

const SECRETS: &str = "org.freedesktop.secrets";
const SERVICE: &str = "org.freedesktop.Secret.Service";
const ITEM: &str = "org.freedesktop.Secret.Item";
const PROMPT: &str = "org.freedesktop.Secret.Prompt";
const ROOT: &str = "/org/freedesktop/secrets";
const NOWHERE: &str = "/";

type Sent = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);
type Attributes = HashMap<String, String>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub host: String,
    pub share: Option<String>,
    pub person: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Remembered {
    pub login: Login,
    item: OwnedObjectPath,
}

#[derive(Debug)]
pub struct Keyring {
    bus: Connection,
    session: OwnedObjectPath,
    sealing: SealedWith,
}

struct SealedWith(Sealing);

#[derive(Debug)]
pub struct Knocked<T> {
    pub answer: Result<T, Error>,
    pub remembered: Option<Login>,
    pub was_wrong: bool,
}

impl std::fmt::Debug for SealedWith {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Sealing")
    }
}

impl Place {
    fn attributes(&self) -> Attributes {
        const SCHEMA: &str = "org.vde.files.share";

        Attributes::from([
            ("xdg:schema".to_owned(), SCHEMA.to_owned()),
            ("server".to_owned(), self.host.to_lowercase()),
        ])
    }

    fn lowercase_share(&self) -> Option<String> {
        self.share.as_ref().map(|share| share.to_lowercase())
    }

    fn rank(&self, kept: &Attributes) -> u8 {
        match (self.lowercase_share(), kept.get("share")) {
            (Some(share), Some(kept)) if share == *kept => 0,
            (None, None) | (Some(_), None) => 1,
            _ => 2,
        }
    }
}

impl Keyring {
    pub fn here() -> Result<Self, KeyringError> {
        let bus = block_on(Connection::session()).map_err(not_there)?;

        Self::over(bus)
    }

    pub fn over(bus: Connection) -> Result<Self, KeyringError> {
        const SEALED: &str = "dh-ietf1024-sha256-aes128-cbc-pkcs7";

        let (offer, public) = Offer::made().map_err(|source| KeyringError::NotSealed { source })?;

        block_on(async {
            let answer = bus
                .call_method(
                    Some(SECRETS),
                    ROOT,
                    Some(SERVICE),
                    "OpenSession",
                    &(SEALED, Variant::from(public)),
                )
                .await
                .map_err(not_there)?;
            let (theirs, session): (OwnedVariant, OwnedObjectPath) = read(&answer)?;
            let theirs = Vec::<u8>::try_from(theirs).map_err(|_| KeyringError::Garbled)?;
            let sealing = offer.answered(&theirs).ok_or(KeyringError::Garbled)?;

            Ok(Self {
                bus,
                session,
                sealing: SealedWith(sealing),
            })
        })
    }

    pub const fn bus(&self) -> &Connection {
        &self.bus
    }

    pub fn remembered(&self, place: &Place) -> Result<Option<Remembered>, KeyringError> {
        block_on(async {
            let mut wanted = place.attributes();

            if let Some(person) = &place.person {
                wanted.insert("user".to_owned(), person.clone());
            }

            let mut best: Option<(u8, OwnedObjectPath, Attributes)> = None;

            for item in self.opened(&wanted).await? {
                let attributes = self.attributes_of(&item).await?;
                let rank = place.rank(&attributes);

                if best.as_ref().is_none_or(|(known, ..)| rank < *known) {
                    best = Some((rank, item, attributes));
                }
            }

            let Some((_, item, attributes)) = best else {
                return Ok(None);
            };

            let answer = self
                .asked(&item, ITEM, "GetSecret", &(&self.session,))
                .await?;
            let ((_, begins, sent, _),): (Sent,) = read(&answer)?;
            let revealed = self
                .sealing
                .0
                .receives(&begins, &sent)
                .ok_or(KeyringError::Garbled)?;
            let password = std::str::from_utf8(revealed.reveal())
                .map(Secret::of)
                .map_err(|_| KeyringError::Garbled)?;
            let name = attributes.get("user").cloned().unwrap_or_default();

            Ok(Some(Remembered {
                login: Login { name, password },
                item,
            }))
        })
    }

    pub fn remember(&self, place: &Place, login: &Login) -> Result<(), KeyringError> {
        const DEFAULT: &str = "/org/freedesktop/secrets/aliases/default";
        const COLLECTION: &str = "org.freedesktop.Secret.Collection";

        let plain = Bytes::of(login.password.reveal().as_bytes());
        let (begins, sealed) = self
            .sealing
            .0
            .sends(&plain)
            .map_err(|source| KeyringError::NotSealed { source })?;
        let mut attributes = place.attributes();

        attributes.extend(
            place
                .lowercase_share()
                .map(|share| ("share".to_owned(), share)),
        );

        block_on(async {
            for item in self.opened(&place.attributes()).await? {
                if self.attributes_of(&item).await?.get("share") == attributes.get("share") {
                    self.delete(&item).await?;
                }
            }

            attributes.insert("user".to_owned(), login.name.clone());

            let label = match &place.share {
                Some(share) => words::kept_password_of_a_share(&place.host, share),
                None => words::kept_password_of_a_host(&place.host),
            };
            let properties = HashMap::from([
                ("org.freedesktop.Secret.Item.Label", Variant::from(label)),
                (
                    "org.freedesktop.Secret.Item.Attributes",
                    Variant::from(attributes),
                ),
            ]);
            let secret: Sent = (
                self.session.clone(),
                begins,
                sealed,
                "text/plain".to_owned(),
            );
            let answer = self
                .asked(
                    &OwnedObjectPath::try_from(DEFAULT).map_err(|_| KeyringError::Garbled)?,
                    COLLECTION,
                    "CreateItem",
                    &(properties, secret, true),
                )
                .await?;
            let (_, prompt): (OwnedObjectPath, OwnedObjectPath) = read(&answer)?;

            self.prompted(&prompt).await
        })
    }

    pub fn forget(&self, remembered: &Remembered) -> Result<(), KeyringError> {
        block_on(self.delete(&remembered.item))
    }

    async fn asked<T: Serialize + DynamicType>(
        &self,
        path: &OwnedObjectPath,
        interface: &str,
        method: &str,
        told: &T,
    ) -> Result<Message, KeyringError> {
        self.bus
            .call_method(Some(SECRETS), path.as_str(), Some(interface), method, told)
            .await
            .map_err(refused)
    }

    async fn opened(&self, wanted: &Attributes) -> Result<Vec<OwnedObjectPath>, KeyringError> {
        let root = OwnedObjectPath::try_from(ROOT).map_err(|_| KeyringError::Garbled)?;
        let answer = self
            .asked(&root, SERVICE, "SearchItems", &(wanted,))
            .await?;
        let (mut open, locked): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) = read(&answer)?;

        if !locked.is_empty() {
            let answer = self.asked(&root, SERVICE, "Unlock", &(&locked,)).await?;
            let (_, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) = read(&answer)?;

            self.prompted(&prompt).await?;
            open.extend(locked);
        }

        Ok(open)
    }

    async fn attributes_of(&self, item: &OwnedObjectPath) -> Result<Attributes, KeyringError> {
        let answer = self
            .asked(
                item,
                "org.freedesktop.DBus.Properties",
                "Get",
                &(ITEM, "Attributes"),
            )
            .await?;
        let attributes: OwnedVariant = read(&answer)?;

        Attributes::try_from(attributes).map_err(|_| KeyringError::Garbled)
    }

    async fn delete(&self, item: &OwnedObjectPath) -> Result<(), KeyringError> {
        let answer = self.asked(item, ITEM, "Delete", &()).await?;
        let prompt: OwnedObjectPath = read(&answer)?;

        self.prompted(&prompt).await
    }

    async fn prompted(&self, prompt: &OwnedObjectPath) -> Result<(), KeyringError> {
        if prompt.as_str() == NOWHERE {
            return Ok(());
        }

        let rule = MatchRule::builder()
            .msg_type(Kind::Signal)
            .interface(PROMPT)
            .member("Completed")
            .path(prompt.as_str())
            .build()
            .map_err(refused)?;
        let mut answered = MessageStream::for_match_rule(rule, &self.bus, None)
            .await
            .map_err(refused)?;

        self.asked(prompt, PROMPT, "Prompt", &("",)).await?;

        let message = poll_fn(|context| Pin::new(&mut answered).poll_next(context))
            .await
            .ok_or(KeyringError::Dismissed)?
            .map_err(refused)?;
        let (is_dismissed, _): (bool, OwnedVariant) = read(&message)?;

        if is_dismissed {
            return Err(KeyringError::Dismissed);
        }

        Ok(())
    }
}

pub fn knocked<T>(
    place: &Place,
    login: &Login,
    is_typed: bool,
    keyring: impl FnOnce() -> Result<Keyring, KeyringError>,
    mut tries: impl FnMut(&Login) -> Result<T, Error>,
) -> Knocked<T> {
    let answer = tries(login);
    let as_it_was = |answer| Knocked {
        answer,
        remembered: None,
        was_wrong: false,
    };

    if is_typed || !matches!(answer, Err(Error::WantsALogin { .. })) {
        return as_it_was(answer);
    }

    let kept = keyring().and_then(|keyring| {
        keyring
            .remembered(place)
            .map(|kept| kept.map(|kept| (keyring, kept)))
    });
    let (keyring, kept) = match kept {
        Ok(Some(found)) => found,
        Ok(None) => return as_it_was(answer),

        Err(error) => {
            eprintln!("vde-files: the keyring was not asked: {error}");
            return as_it_was(answer);
        }
    };
    let answer = tries(&kept.login);
    let was_wrong = matches!(answer, Err(Error::WantsALogin { is_wrong: true, .. }));

    if was_wrong && let Err(error) = keyring.forget(&kept) {
        eprintln!("vde-files: a password that no longer works stays kept: {error}");
    }

    Knocked {
        answer,
        remembered: Some(kept.login),
        was_wrong,
    }
}

fn read<T: DeserializeOwned + Type>(message: &Message) -> Result<T, KeyringError> {
    message
        .body()
        .deserialize()
        .map_err(|_| KeyringError::Garbled)
}

fn not_there(source: zbus::Error) -> KeyringError {
    KeyringError::NotThere {
        source: Box::new(source),
    }
}

fn refused(source: zbus::Error) -> KeyringError {
    KeyringError::Refused {
        source: Box::new(source),
    }
}
