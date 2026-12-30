use std::{collections::BTreeMap, future::poll_fn, num::NonZero, pin::Pin, thread, time::Duration};

use futures_core::Stream;
use zbus::{
    Connection, MatchRule, Message, MessageStream, OwnedObjectPath, block_on, message::Type,
};

const AVAHI: &str = "org.freedesktop.Avahi";
const SERVER: &str = "org.freedesktop.Avahi.Server";
const BROWSER: &str = "org.freedesktop.Avahi.ServiceBrowser";
const ANY: i32 = -1;
const IPV4: i32 = 0;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Neighbour {
    pub name: String,
    pub address: String,
}

#[derive(Debug)]
pub struct Neighbours;

type Around = BTreeMap<(String, i32, i32), String>;
type Found = (i32, i32, String, String, String, u32);
type Resolved = (
    i32,
    i32,
    String,
    String,
    String,
    String,
    i32,
    String,
    u16,
    Vec<Vec<u8>>,
    u32,
);

impl Neighbours {
    pub fn watched(told: impl Fn(Vec<Neighbour>) -> bool + Send + 'static) {
        thread::spawn(move || {
            const FIRST: Duration = Duration::from_secs(10);
            const LAST: Duration = Duration::from_secs(600);

            let mut waits = FIRST;

            loop {
                match block_on(look_around(&told)) {
                    Ok(false) => return,
                    Ok(true) => waits = FIRST,
                    Err(_) => {}
                }

                if !told(Vec::new()) {
                    return;
                }

                thread::sleep(waits);
                waits = (waits * 2).min(LAST);
            }
        });
    }
}

async fn look_around(told: &impl Fn(Vec<Neighbour>) -> bool) -> zbus::Result<bool> {
    const MOST_AT_ONCE: Option<NonZero<usize>> = NonZero::new(1024);

    let connection = Connection::system().await?;
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(AVAHI)
        .interface(BROWSER)
        .build()?;

    let mut heard = MessageStream::for_match_rule(rule, &connection, MOST_AT_ONCE).await?;
    let mut around = Around::new();

    let _: OwnedObjectPath = connection
        .call_method(
            Some(AVAHI),
            "/",
            Some(SERVER),
            "ServiceBrowserNew",
            &(ANY, IPV4, "_smb._tcp", "", 0_u32),
        )
        .await?
        .body()
        .deserialize()?;

    loop {
        let message: Message =
            match poll_fn(|context| Pin::new(&mut heard).poll_next(context)).await {
                Some(message) => message?,
                None => return Ok(true),
            };
        let header = message.header();

        let has_changed = match header.member().map(|member| member.to_string()).as_deref() {
            Some("ItemNew") => {
                let found: Found = message.body().deserialize()?;
                let address = resolved(&connection, &found).await;

                address.is_ok_and(|address| {
                    around
                        .insert((found.2, found.0, found.1), address)
                        .is_none()
                })
            }

            Some("ItemRemove") => {
                let gone: Found = message.body().deserialize()?;

                around.remove(&(gone.2, gone.0, gone.1)).is_some()
            }

            Some("Failure") => return Ok(true),
            _ => false,
        };

        if has_changed && !told(listed(&around)) {
            return Ok(false);
        }
    }
}

async fn resolved(connection: &Connection, found: &Found) -> zbus::Result<String> {
    let (interface, protocol, name, kind, domain, _) = found;

    let answer: Resolved = connection
        .call_method(
            Some(AVAHI),
            "/",
            Some(SERVER),
            "ResolveService",
            &(*interface, *protocol, name, kind, domain, IPV4, 0_u32),
        )
        .await?
        .body()
        .deserialize()?;

    Ok(answer.7)
}

fn listed(around: &Around) -> Vec<Neighbour> {
    let mut all: Vec<Neighbour> = around
        .iter()
        .map(|((name, ..), address)| Neighbour {
            name: name.clone(),
            address: address.clone(),
        })
        .collect();

    all.dedup_by(|one, before| one.name == before.name);
    all
}

#[cfg(test)]
mod tests {
    use super::{Around, Neighbour, listed};

    #[test]
    fn a_neighbour_heard_on_several_wires_is_told_of_once() {
        let around: Around = [
            (("nas".to_owned(), 2, 0), "10.0.0.2".to_owned()),
            (("nas".to_owned(), 3, 0), "10.0.1.2".to_owned()),
            (("tower".to_owned(), 2, 0), "10.0.0.3".to_owned()),
        ]
        .into();
        let neighbour = |name: &str, address: &str| Neighbour {
            name: name.to_owned(),
            address: address.to_owned(),
        };

        assert_eq!(
            listed(&around),
            [neighbour("nas", "10.0.0.2"), neighbour("tower", "10.0.0.3"),]
        );
    }
}
