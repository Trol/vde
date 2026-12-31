use std::{
    collections::HashMap,
    future::poll_fn,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use futures_core::Stream;
use vde_toolkit::config::Pictures;
use vde_words::common;
use zbus::{Connection, MatchRule, Message, MessageStream, Variant, block_on, message::Type};

use crate::{
    kept::{NOTIFICATIONS, NOTIFICATIONS_AT, OPENS},
    words,
};

pub const UNTIL_THE_COVER_IS_GONE: Duration = Duration::from_millis(200);

struct Listener {
    shown: Arc<AtomicU32>,
    is_stopped: Arc<AtomicBool>,
    stops: Sender<()>,
}

impl Listener {
    async fn hears(self, mut signals: MessageStream) {
        while let Some(Ok(signal)) =
            poll_fn(|context| Pin::new(&mut signals).poll_next(context)).await
        {
            if stopped_by(&signal) == Some(self.shown.load(Ordering::Relaxed)) {
                self.is_stopped.store(true, Ordering::Relaxed);

                let _ = self.stops.send(());

                return;
            }
        }
    }
}

pub fn waits(delay: u32) -> bool {
    const LEAST_COUNTED: u32 = 2;

    let delay = delay.min(Pictures::LONGEST_DELAY);
    let length = Duration::from_secs(delay.into()).max(UNTIL_THE_COVER_IS_GONE);
    let over = Instant::now() + length;

    let (stops, stopped) = channel();

    let counts = (delay >= LEAST_COUNTED).then(|| {
        thread::spawn(move || {
            if let Err(error) = block_on(counts_down(delay, over, stops)) {
                eprintln!("vde-shot: nobody sees how long it waits: {error}");
            }
        })
    });

    match stopped.recv_timeout(length) {
        Ok(()) => {
            if let Some(counts) = counts {
                let _ = counts.join();
            }

            false
        }

        Err(RecvTimeoutError::Timeout) => true,

        Err(RecvTimeoutError::Disconnected) => {
            thread::sleep(over.saturating_duration_since(Instant::now()));
            true
        }
    }
}

async fn counts_down(delay: u32, over: Instant, stops: Sender<()>) -> zbus::Result<()> {
    let bus = Connection::session().await?;
    let signals = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(NOTIFICATIONS)
        .build()?;

    let signals = MessageStream::for_match_rule(signals, &bus, None).await?;
    let (shown, is_stopped) = (Arc::default(), Arc::default());

    let listener = Listener {
        shown: Arc::clone(&shown),
        is_stopped: Arc::clone(&is_stopped),
        stops,
    };

    thread::spawn(move || block_on(listener.hears(signals)));

    for left in (1..=delay).rev() {
        if is_stopped.load(Ordering::Relaxed) {
            break;
        }

        let number = told(&bus, left, delay, shown.load(Ordering::Relaxed)).await?;

        shown.store(number, Ordering::Relaxed);
        thread::sleep(told_until(left, over).saturating_duration_since(Instant::now()));
    }

    put_away(&bus, shown.load(Ordering::Relaxed)).await
}

async fn put_away(bus: &Connection, number: u32) -> zbus::Result<()> {
    bus.call_method(
        Some(NOTIFICATIONS),
        NOTIFICATIONS_AT,
        Some(NOTIFICATIONS),
        "CloseNotification",
        &number,
    )
    .await
    .map(drop)
}

fn stopped_by(signal: &Message) -> Option<u32> {
    const PUT_AWAY_BY_THE_PERSON: u32 = 2;

    match signal.header().member()?.as_str() {
        "ActionInvoked" => {
            let (number, _): (u32, String) = signal.body().deserialize().ok()?;

            Some(number)
        }

        "NotificationClosed" => {
            let (number, why): (u32, u32) = signal.body().deserialize().ok()?;

            (why == PUT_AWAY_BY_THE_PERSON).then_some(number)
        }

        _ => None,
    }
}

fn told_until(left: u32, over: Instant) -> Instant {
    const LEAVES_IN: Duration = Duration::from_millis(600);

    let after_it = Duration::from_secs(left.saturating_sub(1).into());

    over - after_it.max(LEAVES_IN)
}

async fn told(bus: &Connection, left: u32, delay: u32, before: u32) -> zbus::Result<u32> {
    const ICON: &str = "camera-photo";
    const LASTS: i32 = 1500;
    const STOPS: &str = "process-stop";

    let share = (100 * left / delay).cast_signed();
    let hints = HashMap::from([
        ("value", Variant::from(share)),
        ("transient", Variant::from(true)),
        ("x-canonical-private-synchronous", Variant::from(ICON)),
    ]);
    let (title, body) = (words::picture_in(left), words::delay_seconds(left));
    let actions = [OPENS, common::stop(), STOPS, common::stop()];

    bus.call_method(
        Some(NOTIFICATIONS),
        NOTIFICATIONS_AT,
        Some(NOTIFICATIONS),
        "Notify",
        &(
            words::screenshots(),
            before,
            ICON,
            title.as_str(),
            body.as_str(),
            actions.as_slice(),
            hints,
            LASTS,
        ),
    )
    .await?
    .body()
    .deserialize()
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use zbus::Message;

    use super::{NOTIFICATIONS, NOTIFICATIONS_AT, stopped_by, told_until};

    #[test]
    fn a_click_on_the_seconds_or_putting_them_away_stops_the_wait() {
        let signal = |member| Message::signal(NOTIFICATIONS_AT, NOTIFICATIONS, member);
        let closed = |why: u32| signal("NotificationClosed").build(&(7_u32, why)).unwrap();

        let clicked = signal("ActionInvoked").build(&(7_u32, "default")).unwrap();

        assert_eq!(stopped_by(&clicked), Some(7));
        assert_eq!(stopped_by(&closed(2)), Some(7));
        assert_eq!(stopped_by(&closed(1)), None);
        assert_eq!(stopped_by(&closed(3)), None);
    }

    #[test]
    fn each_second_is_told_until_the_next_and_the_last_is_gone_before_the_picture() {
        let over = Instant::now() + Duration::from_secs(60);

        assert_eq!(over - told_until(3, over), Duration::from_secs(2));
        assert_eq!(over - told_until(2, over), Duration::from_secs(1));
        assert_eq!(over - told_until(1, over), Duration::from_millis(600));
    }
}
