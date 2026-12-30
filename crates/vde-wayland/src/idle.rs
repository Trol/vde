use std::{
    io,
    sync::mpsc::{Receiver, Sender, TryRecvError, channel},
    thread,
    time::Duration,
};

use rustix::{
    event::{PollFd, PollFlags, poll},
    io::Errno,
};
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    backend::WaylandError,
    delegate_noop,
    protocol::{
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
    },
};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{self, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};

use crate::{
    Result,
    hearing::{Globals, Offers},
    wake::Waker,
};

#[derive(Clone, Debug)]
pub struct Idle {
    asks: Sender<Option<Duration>>,
    waker: Waker,
}

#[derive(Debug, Default)]
struct Heard {
    events: Vec<bool>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Drained {
    Stay,
    Changed,
    Closed,
}

impl Idle {
    pub fn watched(told: impl Fn(bool) -> bool + Send + 'static) -> Result<Self> {
        let waker = Waker::new()?;
        let (asks, waiting) = channel();
        let watch = waker.clone();

        thread::spawn(move || follow(&waiting, &watch, &told));
        Ok(Self { asks, waker })
    }

    pub fn after(&self, after: Option<Duration>) {
        let _ = self.asks.send(after);

        self.waker.wake();
    }
}

impl Dispatch<WlRegistry, Offers> for Heard {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &Offers,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Heard: ExtIdleNotifierV1);
delegate_noop!(Heard: ignore WlSeat);

impl Dispatch<ExtIdleNotificationV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_idle_notification_v1::Event::Idled => heard.events.push(true),
            ext_idle_notification_v1::Event::Resumed => heard.events.push(false),
            _ => {}
        }
    }
}

fn follow(waiting: &Receiver<Option<Duration>>, waker: &Waker, told: &impl Fn(bool) -> bool) {
    const FIRST_WAIT: Duration = Duration::from_millis(200);
    const LONGEST_WAIT: Duration = Duration::from_secs(5);

    let mut wanted = None;
    let mut waits = FIRST_WAIT;

    loop {
        if drain(waiting, &mut wanted) == Drained::Closed {
            return;
        }

        if let Some(go_on) = watch_once(waiting, waker, &mut wanted, told) {
            if !go_on {
                return;
            }

            waits = FIRST_WAIT;
        } else {
            thread::sleep(waits);
            waits = (waits * 2).min(LONGEST_WAIT);
        }
    }
}

fn watch_once(
    waiting: &Receiver<Option<Duration>>,
    waker: &Waker,
    wanted: &mut Option<Duration>,
    told: &impl Fn(bool) -> bool,
) -> Option<bool> {
    let connection = Connection::connect_to_env().ok()?;
    let (globals, mut queue) = Globals::offered::<Heard>(&connection).ok()?;

    let notifier: ExtIdleNotifierV1 = globals.bind(&queue.handle(), 1..=2, ()).ok()?;
    let seat: WlSeat = globals.bind(&queue.handle(), 1..=8, ()).ok()?;
    let mut heard = Heard::default();

    let mut notice = arm(&notifier, &seat, &queue.handle(), *wanted);

    loop {
        match drain(waiting, wanted) {
            Drained::Closed => {
                if let Some(notice) = notice.take() {
                    notice.destroy();

                    let _ = queue.flush();
                }

                return Some(false);
            }

            Drained::Changed => {
                if let Some(old) = notice.take() {
                    old.destroy();
                }

                notice = arm(&notifier, &seat, &queue.handle(), *wanted);
            }

            Drained::Stay => {}
        }

        if queue.dispatch_pending(&mut heard).is_err() {
            return Some(true);
        }

        for is_idle in std::mem::take(&mut heard.events) {
            if !told(is_idle) {
                if let Some(notice) = notice.take() {
                    notice.destroy();

                    let _ = queue.flush();
                }

                return Some(false);
            }
        }

        if queue.flush().is_err() {
            return Some(true);
        }

        let Some(reading) = queue.prepare_read() else {
            continue;
        };

        let mut polled = [
            PollFd::from_borrowed_fd(reading.connection_fd(), PollFlags::IN),
            PollFd::from_borrowed_fd(waker.fd(), PollFlags::IN),
        ];

        match poll(&mut polled, None) {
            Ok(_) => {}
            Err(Errno::INTR) => continue,
            Err(_) => return Some(true),
        }

        if !polled[1].revents().is_empty() {
            waker.sleep_again();
            drop(reading);
            continue;
        }

        if !polled[0].revents().is_empty() {
            match reading.read() {
                Ok(_) => {}
                Err(WaylandError::Io(error)) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(_) => return Some(true),
            }
        }
    }
}

fn drain(waiting: &Receiver<Option<Duration>>, wanted: &mut Option<Duration>) -> Drained {
    let mut changed = false;

    loop {
        match waiting.try_recv() {
            Ok(next) => {
                *wanted = next;
                changed = true;
            }

            Err(TryRecvError::Empty) => {
                return if changed {
                    Drained::Changed
                } else {
                    Drained::Stay
                };
            }

            Err(TryRecvError::Disconnected) => return Drained::Closed,
        }
    }
}

fn arm(
    notifier: &ExtIdleNotifierV1,
    seat: &WlSeat,
    handle: &QueueHandle<Heard>,
    after: Option<Duration>,
) -> Option<ExtIdleNotificationV1> {
    let millis = u32::try_from(after?.as_millis()).unwrap_or(u32::MAX);

    Some(notifier.get_idle_notification(millis, seat, handle, ()))
}
