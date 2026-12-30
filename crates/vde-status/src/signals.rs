use std::{future::poll_fn, pin::Pin, task::Poll};

use futures_core::Stream;
use zbus::{Connection, MatchRule, Message, MessageStream, message::Type};

pub struct Ears(Vec<MessageStream>);

impl Ears {
    pub async fn open(
        connection: &Connection,
        rules: impl IntoIterator<Item = MatchRule<'_>>,
    ) -> zbus::Result<Self> {
        let mut streams = Vec::new();

        for rule in rules {
            streams.push(MessageStream::for_match_rule(rule, connection, None).await?);
        }

        Ok(Self(streams))
    }

    pub async fn hear(mut self, says: impl Fn(&Message) -> bool) {
        loop {
            let heard = poll_fn(|context| {
                self.0
                    .iter_mut()
                    .find_map(|stream| match Pin::new(stream).poll_next(context) {
                        Poll::Ready(heard) => Some(Poll::Ready(heard)),
                        Poll::Pending => None,
                    })
                    .unwrap_or(Poll::Pending)
            })
            .await;

            match heard {
                None => return,
                Some(Ok(message)) if !says(&message) => return,
                Some(_) => {}
            }
        }
    }
}

pub async fn heard(
    connection: &Connection,
    service: &str,
    rule: MatchRule<'_>,
    says: impl Fn() -> bool,
) -> zbus::Result<()> {
    let started = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .arg(0, service)
        .build()?;
    let mut heard = MessageStream::for_match_rule(rule, connection, None).await?;
    let mut owned = MessageStream::for_match_rule(started, connection, None).await?;

    if !says() {
        return Ok(());
    }

    loop {
        let is_over = poll_fn(|context| {
            let heard = Pin::new(&mut heard).poll_next(context);

            if heard.is_ready() {
                heard
            } else {
                Pin::new(&mut owned).poll_next(context)
            }
        })
        .await
        .is_none();

        if is_over || !says() {
            return Ok(());
        }
    }
}
