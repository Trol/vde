use std::{
    future::poll_fn,
    pin::Pin,
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

use futures_core::Stream;
use vde_theme::Appearance;
use vde_wayland::Waker;
use zbus::{Connection, MatchRule, Message, MessageStream, OwnedVariant, message::Type};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_AT: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const APPEARANCE: &str = "org.freedesktop.appearance";
const COLOUR_SCHEME: &str = "color-scheme";
const LESS_MOTION: &str = "reduced-motion";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    Looks(Option<Appearance>),
    IsStill(bool),
    AllIsSaid,
}

struct Listener {
    sender: Sender<Wanted>,
    waker: Waker,
}

impl Listener {
    fn tell(&self, wanted: Wanted) {
        if self.sender.send(wanted).is_ok() {
            self.waker.wake();
        }
    }

    async fn listen(&self) -> zbus::Result<()> {
        let connection = Connection::session().await?;
        let set = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(SETTINGS)
            .path(PORTAL_AT)
            .build()?;
        let mut set = MessageStream::for_match_rule(set, &connection, None).await?;

        for key in [COLOUR_SCHEME, LESS_MOTION] {
            if let Some(wanted) = asked(&connection, key)
                .await
                .and_then(|value| wanted_by(key, value))
            {
                self.tell(wanted);
            }
        }

        self.tell(Wanted::AllIsSaid);

        while let Some(message) = poll_fn(|context| Pin::new(&mut set).poll_next(context)).await {
            if let Some(wanted) = changed(&message?) {
                self.tell(wanted);
            }
        }

        Ok(())
    }
}

pub fn heard(waker: Waker) -> Receiver<Wanted> {
    let (sender, receiver) = channel();
    let listener = Listener { sender, waker };

    thread::spawn(move || {
        if zbus::block_on(listener.listen()).is_err() {
            listener.tell(Wanted::AllIsSaid);
        }
    });

    receiver
}

async fn asked(connection: &Connection, key: &str) -> Option<u32> {
    let answer = connection
        .call_method(
            Some(PORTAL),
            PORTAL_AT,
            Some(SETTINGS),
            "ReadOne",
            &(APPEARANCE, key),
        )
        .await
        .ok()?;
    let body = answer.body();
    let said: OwnedVariant = body.deserialize().ok()?;

    u32::try_from(said).ok()
}

fn changed(message: &Message) -> Option<Wanted> {
    let header = message.header();

    if header.member()?.as_str() != "SettingChanged" {
        return None;
    }

    let body = message.body();
    let (group, key, value): (String, String, OwnedVariant) = body.deserialize().ok()?;

    (group == APPEARANCE)
        .then(|| wanted_by(&key, u32::try_from(value).ok()?))
        .flatten()
}

fn wanted_by(key: &str, value: u32) -> Option<Wanted> {
    match (key, value) {
        (COLOUR_SCHEME, 1) => Some(Wanted::Looks(Some(Appearance::Dark))),
        (COLOUR_SCHEME, 2) => Some(Wanted::Looks(Some(Appearance::Light))),
        (COLOUR_SCHEME, _) => Some(Wanted::Looks(None)),
        (LESS_MOTION, value) => Some(Wanted::IsStill(value != 0)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use vde_theme::Appearance;
    use zbus::{Message, Variant};

    use super::{APPEARANCE, COLOUR_SCHEME, PORTAL_AT, SETTINGS, Wanted, changed};

    #[test]
    fn a_desktop_that_changes_its_colours_is_heard_and_other_changes_are_not() {
        let told = |group: &str, key: &str, value: u32| {
            let message = Message::signal(PORTAL_AT, SETTINGS, "SettingChanged")
                .build(&(group, key, Variant::from(value)))
                .unwrap();

            changed(&message)
        };

        assert_eq!(
            told(APPEARANCE, COLOUR_SCHEME, 2),
            Some(Wanted::Looks(Some(Appearance::Light)))
        );
        assert_eq!(
            told(APPEARANCE, COLOUR_SCHEME, 0),
            Some(Wanted::Looks(None))
        );
        assert_eq!(told("org.kde.kdeglobals", COLOUR_SCHEME, 2), None);
        assert_eq!(told(APPEARANCE, "accent-color", 2), None);
    }
}
