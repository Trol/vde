use std::{future::poll_fn, pin::Pin};

use futures_core::Stream;
use zbus::{Connection, MatchRule, MessageStream, message::Type};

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
