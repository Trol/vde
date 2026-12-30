use std::{
    fmt, io,
    ops::RangeInclusive,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use parking_lot::Mutex;
use rustix::{
    event::{PollFd, PollFlags, poll},
    io::Errno,
};
use wayland_client::{
    Connection, Dispatch, DispatchError, EventQueue, Proxy, QueueHandle,
    backend::{
        Backend, ObjectData, ObjectId, ReadEventsGuard, WaylandError,
        protocol::{Argument, Message},
    },
    globals::{Global, GlobalError},
    protocol::{
        wl_display,
        wl_registry::{self, WlRegistry},
    },
};

pub struct Queue<S> {
    events: EventQueue<S>,
    connection: Connection,
}

#[derive(Debug)]
pub struct Globals {
    registry: WlRegistry,
    offers: Offers,
}

#[derive(Clone, Debug, Default)]
pub struct Offers(Arc<Mutex<Vec<Global>>>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotThere;

struct Register {
    offers: Offers,
    onward: Arc<dyn ObjectData>,
    is_begun: AtomicBool,
}

#[derive(Default)]
struct Answered(AtomicBool);

impl<S> Queue<S> {
    pub fn on(connection: &Connection) -> Self {
        Self {
            events: connection.new_event_queue(),
            connection: connection.clone(),
        }
    }

    pub const fn connection(&self) -> &Connection {
        &self.connection
    }

    pub fn handle(&self) -> QueueHandle<S> {
        self.events.handle()
    }

    pub fn flush(&self) -> Result<(), WaylandError> {
        self.connection.flush()
    }

    pub fn dispatch_pending(&mut self, state: &mut S) -> Result<usize, DispatchError> {
        self.events.dispatch_pending(state)
    }

    pub fn prepare_read(&self) -> Option<ReadEventsGuard> {
        self.connection.prepare_read()
    }

    pub fn hear(&mut self, state: &mut S) -> Result<usize, DispatchError> {
        self.hear_unless(state, || false)
    }

    pub fn catch_up(&mut self, state: &mut S) -> Result<(), DispatchError> {
        let answered = asked(&self.connection)?;

        while !answered.is_there() {
            self.hear_unless(state, || answered.is_there())?;
        }

        self.events.dispatch_pending(state).map(|_| ())
    }

    fn hear_unless(
        &mut self,
        state: &mut S,
        is_enough: impl Fn() -> bool,
    ) -> Result<usize, DispatchError> {
        let reading = self.connection.prepare_read();
        let heard = self.events.dispatch_pending(state)?;

        self.connection.flush()?;

        let Some(reading) = reading.filter(|_| heard == 0 && !is_enough()) else {
            return Ok(heard);
        };

        read_when_it_comes(reading)?;
        self.events.dispatch_pending(state)
    }
}

impl<S> fmt::Debug for Queue<S> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.events.fmt(formatter)
    }
}

impl<S> AsFd for Queue<S> {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.events.as_fd()
    }
}

impl Globals {
    pub fn offered<S>(connection: &Connection) -> Result<(Self, Queue<S>), GlobalError>
    where
        S: Dispatch<WlRegistry, Offers> + 'static,
    {
        let queue = Queue::on(connection);
        let offers = Offers::default();

        let register = Arc::new(Register {
            offers: offers.clone(),
            onward: queue
                .handle()
                .make_data::<WlRegistry, Offers>(offers.clone()),
            is_begun: AtomicBool::new(false),
        });
        let registry = connection
            .display()
            .send_constructor(wl_display::Request::GetRegistry {}, register.clone())?;
        let answered = asked(connection)?;

        while !answered.is_there() {
            let reading = connection.prepare_read();

            connection.flush()?;

            if let Some(reading) = reading.filter(|_| !answered.is_there()) {
                read_when_it_comes(reading)?;
            }
        }

        register.is_begun.store(true, Ordering::Release);
        Ok((Self { registry, offers }, queue))
    }

    pub const fn contents(&self) -> &Offers {
        &self.offers
    }

    pub const fn registry(&self) -> &WlRegistry {
        &self.registry
    }

    pub fn bind<I, S, U>(
        &self,
        queue: &QueueHandle<S>,
        versions: RangeInclusive<u32>,
        data: U,
    ) -> Result<I, NotThere>
    where
        I: Proxy + 'static,
        S: Dispatch<I, U> + 'static,
        U: Send + Sync + 'static,
    {
        let wanted = I::interface().name;
        let (name, version) = self
            .offers
            .with_list(|offers| {
                let offer = offers.iter().find(|offer| offer.interface == wanted)?;

                Some((offer.name, offer.version))
            })
            .filter(|(_, version)| version >= versions.start())
            .ok_or(NotThere)?;

        Ok(self
            .registry
            .bind(name, version.min(*versions.end()), queue, data))
    }
}

impl Offers {
    pub fn with_list<T>(&self, seen: impl FnOnce(&[Global]) -> T) -> T {
        seen(&self.0.lock())
    }

    pub fn clone_list(&self) -> Vec<Global> {
        self.0.lock().clone()
    }

    fn hear(&self, message: &Message<ObjectId, OwnedFd>) {
        match (message.opcode, message.args.as_slice()) {
            (
                wl_registry::EVT_GLOBAL_OPCODE,
                [
                    Argument::Uint(name),
                    Argument::Str(Some(interface)),
                    Argument::Uint(version),
                ],
            ) => self.0.lock().push(Global {
                name: *name,
                interface: interface.to_string_lossy().into_owned(),
                version: *version,
            }),

            (wl_registry::EVT_GLOBAL_REMOVE_OPCODE, [Argument::Uint(gone)]) => {
                self.0.lock().retain(|offer| offer.name != *gone);
            }

            _ => {}
        }
    }
}

impl ObjectData for Register {
    fn event(
        self: Arc<Self>,
        backend: &Backend,
        message: Message<ObjectId, OwnedFd>,
    ) -> Option<Arc<dyn ObjectData>> {
        self.offers.hear(&message);

        if self.is_begun.load(Ordering::Acquire) {
            Arc::clone(&self.onward).event(backend, message)
        } else {
            None
        }
    }

    fn destroyed(&self, _: ObjectId) {}

    fn data_as_any(&self) -> &dyn std::any::Any {
        &self.offers
    }
}

impl Answered {
    fn is_there(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

impl ObjectData for Answered {
    fn event(
        self: Arc<Self>,
        _: &Backend,
        _: Message<ObjectId, OwnedFd>,
    ) -> Option<Arc<dyn ObjectData>> {
        self.0.store(true, Ordering::Release);
        None
    }

    fn destroyed(&self, _: ObjectId) {}
}

fn asked(connection: &Connection) -> Result<Arc<Answered>, WaylandError> {
    let answered = Arc::new(Answered::default());

    connection
        .send_request(
            &connection.display(),
            wl_display::Request::Sync {},
            Some(answered.clone()),
        )
        .map_err(|_| WaylandError::Io(Errno::PIPE.into()))?;
    Ok(answered)
}

fn read_when_it_comes(reading: ReadEventsGuard) -> Result<(), WaylandError> {
    loop {
        let connection = reading.connection_fd();
        let mut watched = [PollFd::from_borrowed_fd(connection, PollFlags::IN)];

        match poll(&mut watched, None) {
            Ok(_) => break,
            Err(Errno::INTR) => {}
            Err(error) => return Err(WaylandError::Io(error.into())),
        }
    }

    match reading.read() {
        Ok(_) => Ok(()),
        Err(WaylandError::Io(error)) if error.kind() == io::ErrorKind::WouldBlock => Ok(()),
        Err(source) => Err(source),
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        os::unix::net::UnixStream,
        sync::mpsc::channel,
        thread,
        time::Duration,
    };

    use wayland_client::{Connection, Dispatch, QueueHandle, protocol::wl_registry::WlRegistry};

    use super::{Globals, Offers, Queue};

    #[derive(Default)]
    struct Heard;

    impl Dispatch<WlRegistry, Offers> for Heard {
        fn event(
            _: &mut Self,
            _: &WlRegistry,
            _: <WlRegistry as wayland_client::Proxy>::Event,
            _: &Offers,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    fn said(object: u32, opcode: u32, words: &[u32]) -> Vec<u8> {
        let length = 8 + 4 * words.len() as u32;

        [object, length << 16 | opcode]
            .iter()
            .chain(words)
            .flat_map(|word| word.to_ne_bytes())
            .collect()
    }

    fn answers(mut stream: UnixStream) {
        const DISPLAY: u32 = 1;
        const SYNC: u32 = 0;
        const DELETED: u32 = 1;

        let mut request = [0_u8; 12];

        while stream.read_exact(&mut request).is_ok() {
            let word = |at: usize| {
                let bytes = [0, 1, 2, 3].map(|byte| request[at + byte]);

                u32::from_ne_bytes(bytes)
            };
            let (opcode, made) = (word(4) & 0xffff, word(8));

            let answer = if opcode == SYNC {
                [said(made, 0, &[0]), said(DISPLAY, DELETED, &[made])].concat()
            } else {
                said(made, 0, &[7, 3, u32::from_ne_bytes(*b"wl\0\0"), 5])
            };

            if stream.write_all(&answer).is_err() {
                return;
            }
        }
    }

    #[test]
    fn an_answer_is_never_lost_to_another_who_hears_over_the_same_connection() {
        const PATIENCE: Duration = Duration::from_secs(20);
        const TIMES: usize = 20_000;

        let (ours, theirs) = UnixStream::pair().unwrap();
        let connection = Connection::from_socket(ours).unwrap();
        let mut listening = Queue::<Heard>::on(&connection);
        let mut asking = Queue::<Heard>::on(&connection);
        let (tells, told) = channel();

        thread::spawn(move || answers(theirs));
        thread::spawn(move || while listening.hear(&mut Heard).is_ok() {});
        thread::spawn(move || {
            for _ in 0..TIMES {
                asking.catch_up(&mut Heard).unwrap();
            }

            tells.send(()).unwrap();
        });

        told.recv_timeout(PATIENCE).unwrap();
    }

    #[test]
    fn what_is_offered_is_known_before_anything_is_asked_for() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let connection = Connection::from_socket(ours).unwrap();

        thread::spawn(move || answers(theirs));

        let (globals, _queue) = Globals::offered::<Heard>(&connection).unwrap();
        let offered = globals.contents().clone_list();

        assert_eq!(offered.len(), 1);
        assert_eq!(offered[0].interface, "wl");
        assert_eq!((offered[0].name, offered[0].version), (7, 5));
    }
}
