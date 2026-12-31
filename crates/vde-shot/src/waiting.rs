use std::{
    collections::HashMap,
    thread,
    time::{Duration, Instant},
};

use vde_toolkit::config::Pictures;
use zbus::{Connection, Variant, block_on};

use crate::{
    kept::{NOTIFICATIONS, NOTIFICATIONS_AT},
    words,
};

pub const UNTIL_THE_COVER_IS_GONE: Duration = Duration::from_millis(200);

pub fn waits(delay: u32) {
    const LEAST_COUNTED: u32 = 2;

    let delay = delay.min(Pictures::LONGEST_DELAY);
    let length = Duration::from_secs(delay.into()).max(UNTIL_THE_COVER_IS_GONE);
    let over = Instant::now() + length;

    if delay >= LEAST_COUNTED {
        thread::spawn(move || {
            if let Err(error) = block_on(counts_down(delay, over)) {
                eprintln!("vde-shot: nobody sees how long it waits: {error}");
            }
        });
    }

    thread::sleep(length);
}

async fn counts_down(delay: u32, over: Instant) -> zbus::Result<()> {
    let bus = Connection::session().await?;
    let mut number = 0;

    for left in (1..=delay).rev() {
        number = told(&bus, left, delay, number).await?;
        thread::sleep(told_until(left, over).saturating_duration_since(Instant::now()));
    }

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

fn told_until(left: u32, over: Instant) -> Instant {
    const LEAVES_IN: Duration = Duration::from_millis(600);

    let after_it = Duration::from_secs(left.saturating_sub(1).into());

    over - after_it.max(LEAVES_IN)
}

async fn told(bus: &Connection, left: u32, delay: u32, before: u32) -> zbus::Result<u32> {
    const ICON: &str = "camera-photo";
    const LASTS: i32 = 1500;

    let share = (100 * left / delay).cast_signed();
    let hints = HashMap::from([
        ("value", Variant::from(share)),
        ("transient", Variant::from(true)),
        ("x-canonical-private-synchronous", Variant::from(ICON)),
    ]);
    let (title, body) = (words::picture_in(left), words::delay_seconds(left));
    let actions: [&str; 0] = [];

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

    use super::told_until;

    #[test]
    fn each_second_is_told_until_the_next_and_the_last_is_gone_before_the_picture() {
        let over = Instant::now() + Duration::from_secs(60);

        assert_eq!(over - told_until(3, over), Duration::from_secs(2));
        assert_eq!(over - told_until(2, over), Duration::from_secs(1));
        assert_eq!(over - told_until(1, over), Duration::from_millis(600));
    }
}
