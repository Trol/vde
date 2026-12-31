use std::{collections::HashMap, thread, time::Duration};

use zbus::{MatchRule, Message, Variant, block_on, connection::Builder, message::Type};

use crate::signals::Ears;

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_AT: &str = "/org/freedesktop/Notifications";
const DEFAULT: &str = "default";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tidings {
    pub program: String,
    pub icon: String,
    pub title: String,
    pub body: String,
    pub does: String,
    pub is_urgent: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heeded {
    Pressed { token: Option<String> },
    PutAway,
}

#[derive(Clone, Debug, Default)]
struct Awaited {
    number: u32,
    token: Option<String>,
}

impl Tidings {
    pub fn told(self, entry: &'static str, heeded: impl FnOnce(Heeded) + Send + 'static) {
        thread::spawn(move || {
            let answer = block_on(self.told_and_awaited(entry)).unwrap_or_else(|error| {
                eprintln!("{entry}: nobody was told: {error}");
                Heeded::PutAway
            });

            heeded(answer);
        });
    }

    async fn told_and_awaited(&self, entry: &str) -> zbus::Result<Heeded> {
        const LONGEST_ANSWER: Duration = Duration::from_secs(5);
        const URGENT: u8 = 2;
        const USUAL: u8 = 1;
        const AS_USUAL: i32 = -1;

        let bus = Builder::session()
            .method_timeout(LONGEST_ANSWER)
            .build()
            .await?;
        let ears = Ears::open(&bus, [heard_from_them()?]).await?;
        let hints = HashMap::from([
            ("desktop-entry", Variant::from(entry)),
            (
                "urgency",
                Variant::from(if self.is_urgent { URGENT } else { USUAL }),
            ),
        ]);
        let actions: &[&str] = if self.does.is_empty() {
            &[]
        } else {
            &[DEFAULT, &self.does]
        };

        let number = bus
            .call_method(
                Some(NOTIFICATIONS),
                NOTIFICATIONS_AT,
                Some(NOTIFICATIONS),
                "Notify",
                &(
                    self.program.as_str(),
                    0_u32,
                    self.icon.as_str(),
                    self.title.as_str(),
                    self.body.as_str(),
                    actions,
                    hints,
                    AS_USUAL,
                ),
            )
            .await?
            .body()
            .deserialize()?;

        let heeded = awaited(ears, number).await;

        drop(bus);
        Ok(heeded)
    }
}

impl Awaited {
    fn hears(&mut self, member: &str, number: u32, said: &str) -> Option<Heeded> {
        if number != self.number {
            return None;
        }

        match member {
            "ActivationToken" => {
                self.token = Some(said.to_owned());
                None
            }

            "ActionInvoked" => Some(Heeded::Pressed {
                token: self.token.take(),
            }),

            "NotificationClosed" => Some(Heeded::PutAway),
            _ => None,
        }
    }
}

fn heard_from_them() -> zbus::Result<MatchRule<'static>> {
    MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(NOTIFICATIONS)
        .build()
}

async fn awaited(ears: Ears, number: u32) -> Heeded {
    let known = parking_lot::Mutex::new((
        Awaited {
            number,
            token: None,
        },
        None,
    ));

    ears.hear(|message| {
        let (awaited, answer) = &mut *known.lock();

        *answer = said_in(message)
            .and_then(|(member, number, said)| awaited.hears(&member, number, &said));
        answer.is_none()
    })
    .await;

    known.into_inner().1.unwrap_or(Heeded::PutAway)
}

fn said_in(message: &Message) -> Option<(String, u32, String)> {
    let member = message.header().member()?.to_string();
    let body = message.body();

    if let Ok((number, said)) = body.deserialize::<(u32, String)>() {
        return Some((member, number, said));
    }

    let (number, _): (u32, u32) = body.deserialize().ok()?;

    Some((member, number, String::new()))
}

#[cfg(test)]
mod tests {
    use zbus::Message;

    use super::{Awaited, Heeded, NOTIFICATIONS, NOTIFICATIONS_AT, said_in};

    fn heard(awaited: &mut Awaited, message: &Message) -> Option<Heeded> {
        let (member, number, said) = said_in(message).unwrap();

        awaited.hears(&member, number, &said)
    }

    #[test]
    fn a_press_comes_with_what_opens_a_window_and_that_of_another_notice_is_let_be() {
        let signal = |member| Message::signal(NOTIFICATIONS_AT, NOTIFICATIONS, member);
        let mut awaited = Awaited {
            number: 7,
            token: None,
        };

        let token = signal("ActivationToken").build(&(7_u32, "abc")).unwrap();
        let other = signal("ActionInvoked").build(&(8_u32, "default")).unwrap();
        let pressed = signal("ActionInvoked").build(&(7_u32, "default")).unwrap();

        assert_eq!(heard(&mut awaited, &token), None);
        assert_eq!(heard(&mut awaited, &other), None);
        assert_eq!(
            heard(&mut awaited, &pressed),
            Some(Heeded::Pressed {
                token: Some("abc".to_owned()),
            })
        );
    }

    #[test]
    fn a_notice_that_was_put_away_is_no_longer_waited_for() {
        let closed = Message::signal(NOTIFICATIONS_AT, NOTIFICATIONS, "NotificationClosed")
            .build(&(7_u32, 2_u32))
            .unwrap();
        let mut awaited = Awaited {
            number: 7,
            token: None,
        };

        assert_eq!(heard(&mut awaited, &closed), Some(Heeded::PutAway));
    }
}
