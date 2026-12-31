use std::{
    collections::HashMap,
    env,
    fs::{self, File},
    os::{
        fd::{AsFd, BorrowedFd, OwnedFd},
        unix::{fs::FileExt, net::UnixStream},
    },
    path::PathBuf,
    process::{Child, Command, Stdio},
    rc::Rc,
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{MemfdFlags, memfd_create},
};
use vde_core::{Rect, Size};

use super::{Memory, News, Plane, Source};
use crate::{
    graph::{Graph, Peer, Target, Transport},
    look::{Colours, Look, Matrix, Nits, Offer, Pixel},
    memory::Region,
    pod::{Field, How, Pod, Reader},
    said::{self, Agreed, calls, events},
    wire::{Connection, Heard},
};

const REGISTRY: u32 = 3;
const AFTER_THE_REGISTRY: u32 = 4;
const MEMORY_NAMED: u32 = 4;

const TILED: u64 = 0x0100_0000_0000_0002;
const LINEAR: u64 = 0;

const PATIENCE: Duration = Duration::from_secs(10);
const SIZE: Size = Size {
    width: 64,
    height: 32,
};

const CONFIG: &str = r#"
context.properties = {
    core.daemon = true
    core.name = pipewire-0
    support.dbus = false
}
context.spa-libs = {
    support.* = support/libspa-support
}
context.modules = [
    { name = libpipewire-module-protocol-native
      args = { sockets = [ { name = "pipewire-0" } ] } }
    { name = libpipewire-module-access }
    { name = libpipewire-module-metadata }
    { name = libpipewire-module-client-node }
    { name = libpipewire-module-link-factory }
]
"#;

struct Daemon {
    folder: PathBuf,
    child: Child,
}

#[derive(Clone, Copy)]
struct Wanted {
    pixel: Pixel,
    colours: Option<Colours>,
    takes_it_from_the_gpu: bool,
}

struct Block {
    memory: u32,
    offset: u32,
    length: u32,
    chunk: Region,
}

struct Buffer {
    chunk: Region,
    data: Region,
    blocks: Vec<Block>,
    header: Option<Region>,
    damage: Option<(Region, u64)>,
}

#[derive(Clone, Copy, Debug)]
struct Stamp {
    number: u64,
    time: u64,
}

struct Consumer {
    connection: Connection,
    memory: HashMap<u32, Rc<File>>,
    kinds: HashMap<u32, u32>,
    graph: Graph,
    wanted: Vec<Pod>,
    asks_beside: Vec<(u32, i32)>,
    format: Option<Pod>,
    formats_told: usize,
    buffers: Vec<Buffer>,
    node: Option<u32>,
    ports: Vec<(u32, u32)>,
    props: HashMap<String, String>,
    link_failure: Option<String>,
    watched: Option<u32>,
    link: Option<u32>,
}

struct Joined {
    source: Source,
    consumer: Consumer,
    source_node: Option<u32>,
    made: Vec<File>,
    given: Option<super::Picture>,
    refused: usize,
    joins: usize,
    _daemon: Daemon,
}

impl Daemon {
    fn started() -> Self {
        static NUMBERED: AtomicU32 = AtomicU32::new(0);

        let number = NUMBERED.fetch_add(1, Ordering::Relaxed);
        let folder = env::temp_dir().join(format!("vde-stream-{}-{number}", std::process::id()));
        let config = folder.join("daemon.conf");

        fs::create_dir_all(&folder).unwrap();
        fs::write(&config, CONFIG).unwrap();

        let child = Command::new("pipewire")
            .arg("-c")
            .arg(&config)
            .env("PIPEWIRE_RUNTIME_DIR", &folder)
            .env("XDG_RUNTIME_DIR", &folder)
            .env("XDG_CONFIG_HOME", &folder)
            .env_remove("PIPEWIRE_REMOTE")
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .stdin(Stdio::null())
            .spawn()
            .unwrap();

        Self { folder, child }
    }

    fn reached(&self) -> Connection {
        let at = self.folder.join("pipewire-0");
        let asked = Instant::now();

        loop {
            match UnixStream::connect(&at) {
                Ok(socket) => return Connection::over(socket),
                Err(error) => assert!(asked.elapsed() < PATIENCE, "no daemon: {error}"),
            }

            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn wanted_format(wanted: Wanted) -> Pod {
    const MEDIUM: u32 = 1;
    const KIND: u32 = 2;
    const PIXEL: u32 = 0x20001;
    const MODIFIER: u32 = 0x20002;
    const RANGE: u32 = 0x2000c;
    const MATRIX: u32 = 0x2000d;
    const CURVE: u32 = 0x2000e;
    const CORNERS: u32 = 0x2000f;
    const MANDATORY_AND_LEFT_OPEN: u32 = 24;

    let mut fields = vec![
        Field::new(MEDIUM, Pod::Id(2)),
        Field::new(KIND, Pod::Id(1)),
        Field::new(PIXEL, Pod::Id(wanted.pixel.number())),
    ];

    if let Some(colours) = wanted.colours {
        fields.push(Field::new(CURVE, Pod::Id(colours.curve.number())));
        fields.push(Field::new(CORNERS, Pod::Id(colours.corners.number())));
        fields.push(Field::new(MATRIX, Pod::Id(colours.matrix.number())));
        fields.push(Field::new(RANGE, Pod::Id(colours.range.number())));
    }

    if wanted.takes_it_from_the_gpu {
        let modifiers = [TILED, TILED, LINEAR].map(|modifier| Pod::Long(modifier.cast_signed()));

        fields.push(Field {
            key: MODIFIER,
            flags: MANDATORY_AND_LEFT_OPEN,
            pod: Pod::Choice(How::Any, modifiers.to_vec()),
        });
    }

    Pod::Object {
        kind: 0x40003,
        id: said::ENUM_FORMAT,
        fields,
    }
}

impl Consumer {
    fn greeted(connection: Connection, wanted: Vec<Wanted>) -> Self {
        let wanted = wanted.into_iter().map(wanted_format).collect();

        Self::greeted_asking(connection, wanted, Vec::new())
    }

    fn greeted_asking(
        connection: Connection,
        wanted: Vec<Pod>,
        asks_beside: Vec<(u32, i32)>,
    ) -> Self {
        let mut consumer = Self {
            connection,
            memory: HashMap::new(),
            kinds: HashMap::new(),
            graph: Graph::default(),
            wanted,
            asks_beside,
            format: None,
            formats_told: 0,
            buffers: Vec::new(),
            node: None,
            ports: Vec::new(),
            props: HashMap::new(),
            link_failure: None,
            watched: None,
            link: None,
        };
        let ourselves = Pod::dictionary(&[("application.name", "VDE")]);
        let node = Pod::dictionary(&[("node.name", "looks"), ("node.want-driver", "true")]);

        consumer.say(said::CORE, calls::HELLO, vec![Pod::Int(4)]);
        consumer.say(
            said::CLIENT,
            calls::UPDATE_OURSELVES,
            vec![Pod::Struct(ourselves)],
        );
        consumer.say(
            said::CORE,
            calls::CREATE,
            vec![
                Pod::text("client-node"),
                Pod::text("PipeWire:Interface:ClientNode"),
                Pod::Int(6),
                Pod::Struct(node),
                Pod::Int(said::NODE.cast_signed()),
            ],
        );
        consumer.say(
            said::CORE,
            calls::GET_REGISTRY,
            vec![Pod::Int(3), Pod::Int(REGISTRY.cast_signed())],
        );
        consumer.say(
            said::NODE,
            calls::UPDATE,
            vec![
                Pod::Int(3),
                Pod::Int(0),
                Pod::Struct(vec![
                    Pod::Int(1),
                    Pod::Int(0),
                    Pod::Long(5),
                    Pod::Long(1),
                    Pod::Int(0),
                    Pod::Int(0),
                ]),
            ],
        );
        consumer.tell_of_the_port();
        consumer.say(said::NODE, calls::ACTIVATE, vec![Pod::Bool(true)]);
        consumer
    }

    fn say(&mut self, to: u32, what: u8, said: Vec<Pod>) {
        self.connection.say(to, what, said, &[]).unwrap();
    }

    fn agreed(&self) -> Option<Agreed> {
        self.format.as_ref().and_then(Agreed::of)
    }

    fn tell_of_the_port(&mut self) {
        const INPUT: i32 = 0;

        let mut params = self.wanted.clone();

        params.push(said::exchanges());
        params.extend(self.asks_beside.iter().map(|&(kind, length)| Pod::Object {
            kind: 0x40005,
            id: said::META,
            fields: vec![
                Field::new(1, Pod::Id(kind)),
                Field::new(2, Pod::Int(length)),
            ],
        }));

        if let Some(agreed) = self.agreed() {
            params.extend(self.format.clone());
            params.push(said::buffers(
                !agreed.modifiers.is_empty(),
                agreed.size,
                agreed.pixel,
            ));
        }

        let has_a_format = self.format.is_some();
        let kinds = [
            (said::ENUM_FORMAT, 2),
            (said::META, 2),
            (said::EXCHANGE, 2),
            (said::FORMAT, if has_a_format { 6 } else { 4 }),
            (said::BUFFERS, if has_a_format { 2 } else { 0 }),
        ];
        let info = [
            Pod::Long(15),
            Pod::Long(0),
            Pod::Int(0),
            Pod::Int(1),
            Pod::Int(0),
            Pod::Int(kinds.len() as i32),
        ];
        let kinds = kinds
            .into_iter()
            .flat_map(|(kind, flags)| [Pod::Id(kind), Pod::Int(flags)]);
        let head = [
            Pod::Int(INPUT),
            Pod::Int(0),
            Pod::Int(3),
            Pod::Int(params.len() as i32),
        ];

        let info = Pod::Struct(info.into_iter().chain(kinds).collect());

        self.say(
            said::NODE,
            calls::UPDATE_A_PORT,
            head.into_iter().chain(params).chain([info]).collect(),
        );
    }

    fn is_linked_to(&mut self, node: u32) {
        let (from, to) = (
            self.port_of(node).unwrap(),
            self.port_of(self.node.unwrap()).unwrap(),
        );

        let ends = [node, from, self.node.unwrap(), to].map(|end| end.to_string());
        let props = Pod::dictionary(&[
            ("link.output.node", &ends[0]),
            ("link.output.port", &ends[1]),
            ("link.input.node", &ends[2]),
            ("link.input.port", &ends[3]),
        ]);

        self.link = Some(AFTER_THE_REGISTRY);
        self.say(
            said::CORE,
            calls::CREATE,
            vec![
                Pod::text("link-factory"),
                Pod::text("PipeWire:Interface:Link"),
                Pod::Int(3),
                Pod::Struct(props),
                Pod::Int(AFTER_THE_REGISTRY.cast_signed()),
            ],
        );
    }

    fn watches(&mut self, node: u32) {
        self.watched = Some(AFTER_THE_REGISTRY);
        self.say(
            REGISTRY,
            calls::BIND,
            vec![
                Pod::Int(node.cast_signed()),
                Pod::text("PipeWire:Interface:Node"),
                Pod::Int(3),
                Pod::Int(AFTER_THE_REGISTRY.cast_signed()),
            ],
        );
    }

    fn port_of(&self, node: u32) -> Option<u32> {
        self.ports
            .iter()
            .find(|(of, _)| *of == node)
            .map(|(_, port)| *port)
    }

    fn look(&mut self) {
        for heard in self.connection.hear().unwrap() {
            self.take(heard);
        }
    }

    fn take(&mut self, heard: Heard) {
        let Heard {
            by,
            what,
            said,
            mut fds,
        } = heard;
        let mut said = said.into_reader().unwrap();

        match by {
            said::CORE => self.take_from_the_core(what, &mut said, &mut fds),
            said::NODE => self.take_of_the_node(what, &mut said, &mut fds),
            REGISTRY if what == 0 => self.take_a_global(&mut said),
            by if what == 0 && self.watched == Some(by) => self.take_of_the_watched(&mut said),
            by if what == 0 && self.link == Some(by) => self.take_of_the_link(&mut said),
            _ => {}
        }
    }

    fn take_from_the_core(&mut self, what: u8, said: &mut Reader, fds: &mut [Option<OwnedFd>]) {
        match what {
            events::PING => {
                let (id, number) = (said.pod().unwrap(), said.pod().unwrap());

                self.say(said::CORE, calls::PONG, vec![id, number]);
            }

            events::ERROR => {
                let (of, _, _) = (said.number(), said.number(), said.number());
                let why = said.text().unwrap_or_default();

                if of.is_some() && of == self.link {
                    self.link_failure = Some(why);
                }
            }

            events::MEMORY => {
                let (id, kind) = (said.number().unwrap(), said.number().unwrap());
                let fd = fds[said.fd().unwrap()].take().unwrap();

                self.memory.insert(id, Rc::new(File::from(fd)));
                self.kinds.insert(id, kind);
            }

            events::NAMED => {
                let (of, node) = (said.number(), said.number());

                if of == Some(said::NODE) {
                    self.node = node;
                }
            }

            _ => {}
        }
    }

    fn take_a_global(&mut self, said: &mut Reader) {
        let (Some(id), Some(_), Some(interface), Some(_)) =
            (said.number(), said.number(), said.text(), said.number())
        else {
            return;
        };

        if interface == "PipeWire:Interface:Port" {
            let props = said.dictionary().unwrap_or_default();
            let node = props
                .iter()
                .find(|(key, _)| key == "node.id")
                .and_then(|(_, node)| node.parse().ok());

            self.ports.extend(node.map(|node| (node, id)));
        }
    }

    fn take_of_the_watched(&mut self, said: &mut Reader) {
        let (_, _, _) = (said.number(), said.number(), said.number());
        let _ = said.pod();
        let (_, _, _) = (said.number(), said.number(), said.number());
        let _ = said.pod();

        self.props.extend(said.dictionary().unwrap_or_default());
    }

    fn take_of_the_link(&mut self, said: &mut Reader) {
        let parts: Vec<Pod> = std::iter::from_fn(|| said.pod()).collect();

        if let [_, _, _, _, _, _, Pod::Int(state), Pod::Text(why), ..] = parts.as_slice()
            && *state < 0
        {
            self.link_failure = Some(why.clone());
        }
    }

    fn take_of_the_node(&mut self, what: u8, said: &mut Reader, fds: &mut [Option<OwnedFd>]) {
        const CLOCK: u32 = 3;
        const POSITION: u32 = 7;
        const OF_BUFFERS: u32 = 1;
        const START: u32 = 2;

        let mut fd = |at: Option<usize>| fds.get_mut(at?)?.take();

        match what {
            events::TRANSPORT => {
                let (woken, tells) = (fd(said.fd()), fd(said.fd()));
                let record = self.region(said).unwrap();

                self.graph
                    .is_taken_over(Transport {
                        record,
                        woken: woken.unwrap(),
                        tells: tells.unwrap(),
                    })
                    .unwrap();
            }

            events::EXCHANGE => match said.number() {
                Some(CLOCK) => self.graph.clock = self.region(said),

                Some(POSITION) => {
                    self.graph.position = self.region(said);
                    self.graph.follows_its_driver().unwrap();
                }

                _ => {}
            },

            events::COMMAND => {
                if let Some(Pod::Object { id, .. }) = said.pod() {
                    self.graph.runs(id == START).unwrap();
                }
            }

            events::PORT_PARAM => {
                let (_, _) = (said.number(), said.number());

                if said.number() == Some(said::FORMAT) {
                    let _ = said.number();

                    self.format = said.pod().filter(|format| !matches!(format, Pod::None));
                    self.formats_told += usize::from(self.format.is_some());
                    self.buffers.clear();
                    self.tell_of_the_port();
                }
            }

            events::PORT_BUFFERS => self.uses_buffers(said),

            events::PORT_EXCHANGE => {
                let (_, _) = (said.number(), said.number());
                let (mix, kind) = (said.number().unwrap(), said.number());

                if kind == Some(OF_BUFFERS) {
                    let exchange = self.region(said);

                    self.graph.peers.retain(|peer| peer.mix != mix);
                    self.graph.peers.push(Peer { mix, exchange });
                }
            }

            events::TARGET => {
                let id = said.number().unwrap();
                let wakes = fd(said.fd());
                let record = self.region(said);

                self.graph.targets.retain(|target| target.id != id);

                if let (Some(record), Some(wakes)) = (record, wakes) {
                    self.graph.targets.push(Target { id, record, wakes });
                }
            }

            _ => {}
        }
    }

    fn region(&self, said: &mut Reader) -> Option<Region> {
        let (memory, offset, length) = (said.number()?, said.number()?, said.number()?);

        Some(Region::new(
            Rc::clone(self.memory.get(&memory)?),
            offset,
            length,
        ))
    }

    fn uses_buffers(&mut self, said: &mut Reader) {
        let (_, _, _, _) = (said.number(), said.number(), said.number(), said.number());
        let count = said.number().unwrap();

        self.buffers = (0..count)
            .map(|_| {
                let beside = self.region(said).unwrap();
                let (mut at, mut header, mut damage) = (0, None, None);

                for _ in 0..said.number().unwrap() {
                    let (kind, length) = (said.number().unwrap(), said.number().unwrap());

                    if kind == said::HEADER {
                        header = Some(beside.part(at));
                    }

                    if kind == said::DAMAGE {
                        damage = Some((beside.part(at), u64::from(length)));
                    }

                    at += u64::from(length.next_multiple_of(8));
                }

                let blocks: Vec<Block> = (0..u64::from(said.number().unwrap()))
                    .map(|block| {
                        let (kind, memory) = (said.number().unwrap(), said.number().unwrap());
                        let _ = said.number();
                        let (offset, length) = (said.number().unwrap(), said.number().unwrap());

                        assert_eq!(kind, MEMORY_NAMED);

                        Block {
                            memory,
                            offset,
                            length,
                            chunk: beside.part(at + block * 16),
                        }
                    })
                    .collect();
                let Block {
                    memory,
                    offset,
                    length,
                    ..
                } = blocks[0];

                Buffer {
                    chunk: beside.part(at),
                    data: Region::new(Rc::clone(&self.memory[&memory]), offset, length),
                    blocks,
                    header,
                    damage,
                }
            })
            .collect();
    }

    fn shown(&mut self) -> Option<usize> {
        self.handed().first().copied()
    }

    fn handed(&mut self) -> Vec<usize> {
        const HAS_DATA: u32 = 2;

        let found = self
            .graph
            .peers
            .iter()
            .filter_map(|peer| peer.exchange.as_ref())
            .flat_map(|exchange| {
                [0, 8]
                    .into_iter()
                    .filter(|at| *at < exchange.length())
                    .filter_map(|at| {
                        let (status, buffer) =
                            (exchange.word(at).unwrap(), exchange.word(at + 4).unwrap());

                        (status == HAS_DATA && (buffer as usize) < self.buffers.len())
                            .then_some(buffer as usize)
                    })
            })
            .collect();

        self.graph.was_woken().unwrap();
        found
    }

    fn damage(&self, at: usize) -> Option<Vec<Rect>> {
        let (region, length) = self.buffers[at].damage.as_ref()?;

        let areas = (0..length / 16)
            .map(|area| {
                let [x, y, width, height] = [0, 4, 8, 12]
                    .map(|number| region.word(area * 16 + number).unwrap().cast_signed());

                Rect::new(x, y, width, height)
            })
            .take_while(|area| !area.is_empty())
            .collect();

        Some(areas)
    }

    fn stamp(&self, at: usize) -> Stamp {
        const TIME: u64 = 8;
        const NUMBER: u64 = 24;

        let header = self.buffers[at].header.as_ref().unwrap();

        Stamp {
            number: header.long(NUMBER).unwrap(),
            time: header.long(TIME).unwrap(),
        }
    }
}

fn every_look() -> Offer {
    let looks = [
        (Pixel::Xrgb210, Colours::PQ),
        (Pixel::RgbaF16, Colours::LINEAR),
        (Pixel::Xrgb210, Colours::P3),
        (Pixel::Bgrx, Colours::SRGB),
    ]
    .map(|(pixel, colours)| Look {
        pixel,
        colours,
        modifiers: Vec::new(),
        is_in_memory: true,
    });

    Offer {
        size: SIZE,
        looks: looks.to_vec(),
        at_most_a_second: 144,
    }
}

fn planes_of(of: &super::Picture) -> Vec<Plane> {
    let (width, height) = (of.size.width.unsigned_abs(), of.size.height.unsigned_abs());

    if let Some(bytes) = of.pixel.bytes() {
        let stride = width * u32::from(bytes);

        return vec![Plane {
            offset: 0,
            stride,
            length: stride * height,
        }];
    }

    let bytes = if of.pixel == Pixel::P010 { 2 } else { 1 };
    let stride = (width * bytes).next_multiple_of(256);
    let from = (stride * height).next_multiple_of(4096);

    vec![
        Plane {
            offset: 0,
            stride,
            length: stride * height,
        },
        Plane {
            offset: from,
            stride,
            length: stride * height / 2,
        },
    ]
}

fn pattern(buffer: usize, length: u32) -> Vec<u8> {
    (0..length as usize)
        .map(|at| (buffer * 31 + at * 7 + at / 253 + 3) as u8)
        .collect()
}

fn blank(length: u64) -> File {
    let memory = File::from(memfd_create("picture", MemfdFlags::CLOEXEC).unwrap());

    memory.set_len(length).unwrap();
    memory
}

impl Joined {
    fn of(wanted: &[Wanted]) -> Self {
        Self::asking(wanted, &[])
    }

    fn asking(wanted: &[Wanted], beside: &[(u32, i32)]) -> Self {
        let wanted = wanted.iter().copied().map(wanted_format).collect();

        Self::between(every_look(), wanted, beside)
    }

    fn between(offer: Offer, wanted: Vec<Pod>, beside: &[(u32, i32)]) -> Self {
        let daemon = Daemon::started();

        let source = Source::over(daemon.reached(), "vde-screen", offer).unwrap();
        let consumer = Consumer::greeted_asking(daemon.reached(), wanted, beside.to_vec());

        Self {
            source,
            consumer,
            source_node: None,
            made: Vec::new(),
            given: None,
            refused: 0,
            joins: 0,
            _daemon: daemon,
        }
    }

    fn linked(wanted: &[Wanted]) -> Self {
        Self::of(wanted).link()
    }

    fn link(self) -> Self {
        let mut joined = self;

        joined.until("both ends to be there", |joined| {
            let ends = [joined.source_node, joined.consumer.node];

            ends.iter()
                .all(|node| node.is_some_and(|node| joined.consumer.port_of(node).is_some()))
        });
        joined.consumer.is_linked_to(joined.source_node.unwrap());
        joined
    }

    fn until(&mut self, what: &str, mut is_so: impl FnMut(&mut Self) -> bool) {
        let asked = Instant::now();

        while !is_so(self) {
            assert!(asked.elapsed() < PATIENCE, "waited too long for {what}");

            self.waits();
            self.hears();
        }
    }

    fn waits(&self) {
        let fds: Vec<BorrowedFd<'_>> = self
            .source
            .waits_on()
            .chain([self.consumer.connection.as_fd()])
            .chain(
                self.consumer
                    .graph
                    .transport
                    .as_ref()
                    .map(|transport| transport.woken.as_fd()),
            )
            .collect();
        let mut polled: Vec<PollFd<'_>> = fds
            .iter()
            .map(|fd| PollFd::from_borrowed_fd(*fd, PollFlags::IN))
            .collect();
        let soon = Timespec {
            tv_sec: 0,
            tv_nsec: 5_000_000,
        };

        poll(&mut polled, Some(&soon)).unwrap();
    }

    fn hears(&mut self) {
        loop {
            let news = self.source.look().unwrap();

            if news.is_empty() {
                break;
            }

            for news in news {
                match news {
                    News::Named { node, .. } => self.source_node = Some(node),
                    News::Refused => self.refused += 1,
                    News::Joined => self.joins += 1,

                    News::Choose { modifiers, .. } => {
                        self.source.settles_on(modifiers[0]).unwrap();
                    }

                    News::Needs { count, of } => {
                        let planes = planes_of(&of);
                        let length = planes.last().map_or(0, |plane| plane.offset + plane.length);

                        self.made = (0..count).map(|_| blank(length.into())).collect();

                        let memory: Vec<Memory> = self
                            .made
                            .iter()
                            .map(|file| Memory {
                                fd: file.try_clone().unwrap().into(),
                                planes: planes.clone(),
                            })
                            .collect();

                        self.source.give(&memory).unwrap();
                        self.given = Some(of);
                    }

                    _ => {}
                }
            }
        }

        self.consumer.look();
    }

    fn reaches(&mut self, look: (Pixel, Colours)) {
        self.until("that agreement", |joined| {
            let agreed = joined.consumer.agreed();
            let given = joined.given.as_ref().map(|of| (of.pixel, of.colours));

            agreed.map(|agreed| (agreed.pixel, agreed.colours)) == Some(look)
                && given == Some(look)
                && !joined.consumer.buffers.is_empty()
        });
    }

    fn shows(&mut self) -> Stamp {
        let at = self.shows_one();

        self.consumer.stamp(at)
    }

    fn shows_one(&mut self) -> usize {
        let mut shown = None;

        self.until("a picture to be shown", |joined| {
            joined.consumer.handed();

            if joined.source.runs()
                && joined.source.can_show().unwrap()
                && let Some(at) = joined.source.free_one().unwrap()
            {
                joined.source.show(at, Instant::now()).unwrap();
                shown = Some(at);
            }

            shown.is_some()
        });

        let at = shown.unwrap();

        self.until("the picture to arrive", |joined| {
            joined.consumer.handed().contains(&at)
        });
        at
    }

    fn shows_at_once(&mut self) -> usize {
        let at = self.source.free_one().unwrap().unwrap();

        self.source.show(at, Instant::now()).unwrap();
        at
    }

    fn damage_of_what_is_shown(&mut self) -> Vec<Rect> {
        let at = self.shows_one();

        self.consumer.damage(at).unwrap()
    }

    fn agreement(&mut self) -> (Pixel, Colours) {
        self.until("a format", |joined| joined.consumer.agreed().is_some());

        let agreed = self.consumer.agreed().unwrap();

        self.until("buffers", |joined| {
            joined.given.is_some() && !joined.consumer.buffers.is_empty()
        });

        assert_eq!(
            self.given.as_ref().map(|of| (of.pixel, of.colours)),
            Some((agreed.pixel, agreed.colours))
        );
        (agreed.pixel, agreed.colours)
    }
}

const PQ: Wanted = Wanted {
    pixel: Pixel::Xrgb210,
    colours: Some(Colours::PQ),
    takes_it_from_the_gpu: false,
};
const SILENT_TEN_BIT: Wanted = Wanted {
    pixel: Pixel::Xrgb210,
    colours: None,
    takes_it_from_the_gpu: false,
};
const SILENT_BGRX: Wanted = Wanted {
    pixel: Pixel::Bgrx,
    colours: None,
    takes_it_from_the_gpu: false,
};

#[test]
fn a_format_that_is_none_of_the_looks_offered_is_refused() {
    let (ours, theirs) = UnixStream::pair().unwrap();
    let mut daemon = Connection::over(theirs);
    let mut source = Source::over(Connection::over(ours), "vde-screen", every_look()).unwrap();

    let mut said_of = |format| {
        let param = vec![
            Pod::Int(said::OUTPUT),
            Pod::Int(said::OUR_PORT),
            Pod::Id(said::FORMAT),
            Pod::Int(0),
            format,
        ];

        daemon
            .say(said::NODE, events::PORT_PARAM, param, &[])
            .unwrap();

        let news = source.look().unwrap();

        (news, source.agreed().map(|picture| picture.colours))
    };
    let of = |colours| {
        let look = Look {
            pixel: Pixel::Bgrx,
            colours,
            modifiers: Vec::new(),
            is_in_memory: true,
        };
        let offer = Offer {
            looks: vec![look],
            ..every_look()
        };

        said::formats(&offer, None).remove(0)
    };

    assert_eq!(said_of(of(Colours::SRGB)), (vec![], Some(Colours::SRGB)));
    assert_eq!(said_of(of(Colours::PQ)), (vec![News::Refused], None));
    assert_eq!(said_of(of(Colours::SRGB)), (vec![], Some(Colours::SRGB)));
    assert_eq!(said_of(Pod::None), (vec![News::Dropped], None));
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn a_program_that_names_pq_and_bt2020_gets_pq() {
    let mut joined = Joined::linked(&[PQ, SILENT_BGRX]);

    assert_eq!(joined.agreement(), (Pixel::Xrgb210, Colours::PQ));
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn a_program_that_says_nothing_of_colours_is_never_given_pq_or_p3() {
    let mut joined = Joined::linked(&[SILENT_TEN_BIT, SILENT_BGRX]);

    assert_eq!(joined.agreement(), (Pixel::Bgrx, Colours::SRGB));

    let mut joined = Joined::linked(&[SILENT_TEN_BIT]);

    joined.until("the link to fail", |joined| {
        joined.consumer.link_failure.is_some()
    });

    assert!(joined.consumer.agreed().is_none());
    assert!(joined.source.agreed().is_none());
    assert!(joined.given.is_none());
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn a_program_that_takes_bgrx_and_says_nothing_gets_it() {
    let mut joined = Joined::linked(&[SILENT_BGRX]);

    assert_eq!(joined.agreement(), (Pixel::Bgrx, Colours::SRGB));
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn a_picture_of_eight_bytes_a_pixel_arrives_with_the_bytes_that_were_written() {
    let mut joined = Joined::linked(&[Wanted {
        pixel: Pixel::RgbaF16,
        colours: Some(Colours::LINEAR),
        takes_it_from_the_gpu: false,
    }]);

    assert_eq!(joined.agreement(), (Pixel::RgbaF16, Colours::LINEAR));

    let stride = SIZE.width.unsigned_abs() * 8;
    let length = stride * SIZE.height.unsigned_abs();
    let mut seen = None;

    joined.until("a picture", |joined| {
        if joined.source.runs()
            && joined.source.can_show().unwrap()
            && let Some(at) = joined.source.free_one().unwrap()
        {
            joined.made[at]
                .write_all_at(&pattern(at, length), 0)
                .unwrap();
            joined.source.show(at, Instant::now()).unwrap();
        }

        seen = joined.consumer.shown();
        seen.is_some()
    });

    let at = seen.unwrap();
    let buffer = &joined.consumer.buffers[at];
    let bytes: Vec<u8> = (0..u64::from(length))
        .step_by(4)
        .flat_map(|at| buffer.data.word(at).unwrap().to_ne_bytes())
        .collect();

    assert_eq!(buffer.data.length(), u64::from(length));
    assert!(bytes == pattern(at, length), "other bytes arrived");
    assert_eq!(buffer.chunk.word(4).unwrap(), length);
    assert_eq!(buffer.chunk.word(8).unwrap(), stride);
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn the_nits_are_seen_among_the_properties_of_the_node() {
    let mut joined = Joined::of(&[]);

    joined
        .source
        .tells_of_the_light(Nits {
            white: 203,
            brightest: 1000,
        })
        .unwrap();
    joined.until("the node", |joined| joined.source_node.is_some());
    joined.consumer.watches(joined.source_node.unwrap());

    let told = |joined: &mut Joined, white: &str, brightest: &str| {
        let props = &joined.consumer.props;

        props.get("vde.white-nits").map(String::as_str) == Some(white)
            && props.get("vde.brightest-nits").map(String::as_str) == Some(brightest)
    };

    joined.until("the nits", |joined| told(joined, "203", "1000"));
    joined
        .source
        .tells_of_the_light(Nits {
            white: 100,
            brightest: 600,
        })
        .unwrap();
    joined.until("the nits anew", |joined| told(joined, "100", "600"));

    assert_eq!(joined.consumer.props["node.name"], "vde-screen");
}

fn offer_of(wanted: &[(Pixel, Colours)]) -> Offer {
    let mut offer = every_look();

    offer
        .looks
        .retain(|look| wanted.contains(&(look.pixel, look.colours)));
    offer
}

const PQ_LOOK: (Pixel, Colours) = (Pixel::Xrgb210, Colours::PQ);
const PLAIN_LOOK: (Pixel, Colours) = (Pixel::Bgrx, Colours::SRGB);

fn a_film_in_srgb(wanted: &[Wanted]) -> Joined {
    let mut joined = Joined::linked(wanted);

    joined.source.offer(offer_of(&[PLAIN_LOOK])).unwrap();
    joined.reaches(PLAIN_LOOK);
    joined
}

fn assert_later(before: Stamp, after: Stamp) {
    assert!(after.number > before.number, "{before:?} {after:?}");
    assert!(after.time > before.time, "{before:?} {after:?}");
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn a_film_in_srgb_goes_on_in_pq_in_the_same_node_when_hdr_comes() {
    let mut joined = a_film_in_srgb(&[PQ, SILENT_BGRX]);

    let node = joined.source_node;
    let before = joined.shows();

    joined.source.offer(every_look()).unwrap();
    joined.reaches(PQ_LOOK);

    let after = joined.shows();

    assert_later(before, after);

    assert_eq!(joined.source_node, node);
    assert!(joined.consumer.link_failure.is_none());
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn a_program_that_takes_bgrx_alone_goes_on_receiving_when_hdr_comes() {
    let mut joined = a_film_in_srgb(&[SILENT_BGRX]);

    let before = joined.shows();
    let told = joined.consumer.formats_told;

    joined.source.offer(every_look()).unwrap();
    joined.until("a format anew", |joined| {
        joined.consumer.formats_told > told
    });
    joined.reaches(PLAIN_LOOK);

    let after = joined.shows();

    assert_later(before, after);

    assert!(joined.consumer.link_failure.is_none());
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn a_film_in_pq_is_told_the_nits_and_sees_no_new_format_when_hdr_goes() {
    let mut joined = Joined::linked(&[PQ, SILENT_BGRX]);

    joined.reaches(PQ_LOOK);

    let mut before = joined.shows();
    let told = joined.consumer.formats_told;

    joined
        .source
        .tells_of_the_light(Nits {
            white: 100,
            brightest: 100,
        })
        .unwrap();
    joined.consumer.watches(joined.source_node.unwrap());
    joined.until("the nits", |joined| {
        joined.consumer.props.get("vde.brightest-nits") == Some(&"100".to_owned())
    });

    for _ in 0..5 {
        let after = joined.shows();

        assert_later(before, after);
        before = after;
    }

    assert_eq!(joined.consumer.formats_told, told);
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn an_offer_that_crosses_a_format_on_its_way_is_agreed_on_after_it() {
    let mut joined = a_film_in_srgb(&[PQ, SILENT_BGRX]);

    let before = joined.shows();
    let told = joined.consumer.formats_told;

    joined.source.offer(every_look()).unwrap();

    let asked = Instant::now();

    while joined.consumer.formats_told == told {
        assert!(asked.elapsed() < PATIENCE, "no format reached who looks");

        thread::sleep(Duration::from_millis(1));
        joined.consumer.look();
    }

    joined.source.offer(offer_of(&[PLAIN_LOOK])).unwrap();

    joined.until("the stale format to be refused", |joined| {
        joined.refused > 0
    });
    joined.reaches(PLAIN_LOOK);

    assert_later(before, joined.shows());
}

const SILENT_BGRA: Wanted = Wanted {
    pixel: Pixel::Bgra,
    colours: None,
    takes_it_from_the_gpu: false,
};

const WHOLE: Rect = Rect::new(0, 0, SIZE.width, SIZE.height);

const WANTS_A_HEADER: (u32, i32) = (said::HEADER, 32);
const WANTS_DAMAGE: (u32, i32) = (said::DAMAGE, 256);

fn a_window() -> Offer {
    let looks = [Pixel::Bgra, Pixel::Bgrx].map(|pixel| Look {
        pixel,
        colours: Colours::SRGB,
        modifiers: Vec::new(),
        is_in_memory: true,
    });

    Offer {
        looks: looks.to_vec(),
        ..every_look()
    }
}

fn a_film_told_of_damage(wanted: &[Wanted], beside: &[(u32, i32)]) -> Joined {
    let mut joined = Joined::asking(wanted, beside);

    joined.source.offer(offer_of(&[PLAIN_LOOK])).unwrap();

    let mut joined = joined.link();

    joined.reaches(PLAIN_LOOK);
    joined
}

fn dots(count: i32) -> Vec<Rect> {
    (0..count).map(|at| Rect::new(at * 2, at, 1, 1)).collect()
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn the_first_picture_is_whole_and_the_next_say_what_changed_clipped_to_them() {
    let mut joined = a_film_told_of_damage(&[SILENT_BGRX], &[WANTS_A_HEADER, WANTS_DAMAGE]);

    joined.source.changed(&[Rect::new(1, 1, 2, 2)]);

    assert_eq!(joined.damage_of_what_is_shown(), [WHOLE]);

    joined
        .source
        .changed(&[Rect::new(8, 4, 16, 8), Rect::new(60, 30, 10, 10)]);

    assert_eq!(
        joined.damage_of_what_is_shown(),
        [Rect::new(8, 4, 16, 8), Rect::new(60, 30, 4, 2)]
    );
    assert_eq!(joined.damage_of_what_is_shown(), []);
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn what_changed_in_a_picture_that_was_never_handed_over_is_told_with_the_next() {
    let mut joined = a_film_told_of_damage(&[SILENT_BGRX], &[WANTS_A_HEADER, WANTS_DAMAGE]);
    let (one, two) = (Rect::new(1, 1, 2, 2), Rect::new(10, 10, 4, 4));

    joined.damage_of_what_is_shown();
    joined.source.changed(&[one]);
    joined.source.changed(&[two]);

    assert_eq!(joined.damage_of_what_is_shown(), [one, two]);

    joined.until("who looks to be done", |joined| {
        joined.consumer.handed();
        joined.source.can_show().unwrap()
    });
    joined.source.changed(&[one]);
    joined.shows_at_once();
    joined.source.changed(&[two]);

    let at = joined.shows_at_once();

    assert_eq!(joined.consumer.damage(at), Some(vec![two, one]));
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn a_shorter_list_ends_where_a_longer_one_lay_in_the_same_buffer_before() {
    let mut joined = a_film_told_of_damage(&[SILENT_BGRX], &[WANTS_A_HEADER, WANTS_DAMAGE]);
    let one = Rect::new(9, 9, 3, 3);
    let pictures = 2 * joined.consumer.buffers.len();

    joined.damage_of_what_is_shown();

    for areas in [dots(6), vec![one], Vec::new()] {
        for _ in 0..pictures {
            joined.source.changed(&areas);

            assert_eq!(joined.damage_of_what_is_shown(), areas);
        }
    }
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn the_first_picture_after_a_pause_is_whole() {
    let mut joined = a_film_told_of_damage(&[SILENT_BGRX], &[WANTS_A_HEADER, WANTS_DAMAGE]);
    let part = Rect::new(2, 2, 4, 4);

    joined.damage_of_what_is_shown();

    for active in [false, true] {
        joined
            .consumer
            .say(said::NODE, calls::ACTIVATE, vec![Pod::Bool(active)]);
        joined.until("the stream to follow", |joined| {
            joined.consumer.handed();
            joined.source.runs() == active
        });
    }

    joined.source.changed(&[part]);

    assert_eq!(joined.damage_of_what_is_shown(), [WHOLE]);

    joined.source.changed(&[part]);

    assert_eq!(joined.damage_of_what_is_shown(), [part]);
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn past_the_room_who_looks_has_what_changed_is_the_one_area_around_it() {
    let around = |count: i32| Rect::new(0, 0, count * 2 - 1, count);

    for (length, room) in [(256, 16), (64, 4)] {
        let mut joined =
            a_film_told_of_damage(&[SILENT_BGRX], &[WANTS_A_HEADER, (said::DAMAGE, length)]);

        joined.damage_of_what_is_shown();
        joined.source.changed(&dots(room));

        assert_eq!(joined.damage_of_what_is_shown(), dots(room));

        joined.source.changed(&dots(room + 1));

        assert_eq!(joined.damage_of_what_is_shown(), [around(room + 1)]);
    }
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn a_picture_shown_again_and_one_after_who_joins_are_whole() {
    let mut joined = a_film_told_of_damage(&[SILENT_BGRX], &[WANTS_A_HEADER, WANTS_DAMAGE]);
    let part = Rect::new(2, 2, 4, 4);

    joined.damage_of_what_is_shown();
    joined.source.changed(&[part]);

    let at = joined.shows_one();

    assert_eq!(joined.consumer.damage(at), Some(vec![part]));

    joined.until("who looks to be done", |joined| {
        joined.consumer.handed();
        joined.source.can_show().unwrap()
    });
    joined.source.changed(&[part]);
    joined.source.show_again().unwrap();

    assert_eq!(joined.consumer.damage(at), Some(vec![WHOLE]));
    assert_eq!(joined.damage_of_what_is_shown(), [part]);

    let joins = joined.joins;
    let mut second = Consumer::greeted(joined._daemon.reached(), vec![SILENT_BGRX]);

    joined.until("another to be there", |joined| {
        second.look();

        let ends = [joined.source_node, second.node];

        ends.iter()
            .all(|node| node.is_some_and(|node| second.port_of(node).is_some()))
    });
    second.is_linked_to(joined.source_node.unwrap());
    joined.until("the other to join", |joined| {
        second.look();
        joined.joins > joins
    });
    joined.source.changed(&[part]);

    assert_eq!(joined.damage_of_what_is_shown(), [WHOLE]);
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn the_first_picture_of_a_new_agreement_is_whole() {
    let mut joined = a_film_told_of_damage(&[PQ, SILENT_BGRX], &[WANTS_A_HEADER, WANTS_DAMAGE]);
    let part = Rect::new(2, 2, 4, 4);

    joined.damage_of_what_is_shown();
    joined.source.offer(every_look()).unwrap();
    joined.reaches(PQ_LOOK);
    joined.source.changed(&[part]);

    assert_eq!(joined.damage_of_what_is_shown(), [WHOLE]);

    joined.source.changed(&[part]);

    assert_eq!(joined.damage_of_what_is_shown(), [part]);
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn a_program_that_does_not_ask_for_damage_gets_its_pictures_as_before() {
    let mut joined = a_film_told_of_damage(&[SILENT_BGRX], &[WANTS_A_HEADER]);

    let mut before = joined.shows();

    assert!(
        joined
            .consumer
            .buffers
            .iter()
            .all(|one| one.damage.is_none())
    );

    for _ in 0..3 {
        joined.source.changed(&[Rect::new(1, 1, 2, 2)]);

        let after = joined.shows();

        assert_later(before, after);
        before = after;
    }
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn a_program_that_takes_bgra_gets_it_from_a_window_with_its_alpha() {
    for wanted in [vec![SILENT_BGRA, SILENT_BGRX], vec![SILENT_BGRA]] {
        let mut joined = Joined::of(&wanted);

        joined.source.offer(a_window()).unwrap();

        let mut joined = joined.link();

        assert_eq!(joined.agreement(), (Pixel::Bgra, Colours::SRGB));

        let length = SIZE.width.unsigned_abs() * 4 * SIZE.height.unsigned_abs();
        let mut shown = None;

        joined.until("a picture", |joined| {
            joined.consumer.handed();

            if joined.source.runs()
                && joined.source.can_show().unwrap()
                && let Some(at) = joined.source.free_one().unwrap()
            {
                joined.made[at]
                    .write_all_at(&pattern(at, length), 0)
                    .unwrap();
                joined.source.show(at, Instant::now()).unwrap();
                shown = Some(at);
            }

            shown.is_some()
        });

        let at = shown.unwrap();

        joined.until("the picture to arrive", |joined| {
            joined.consumer.handed().contains(&at)
        });

        let data = &joined.consumer.buffers[at].data;
        let bytes: Vec<u8> = (0..u64::from(length))
            .step_by(4)
            .flat_map(|at| data.word(at).unwrap().to_ne_bytes())
            .collect();

        assert!(bytes == pattern(at, length), "other bytes arrived");
    }
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn a_program_that_takes_bgra_alone_is_given_nothing_of_a_screen() {
    let mut joined = Joined::of(&[SILENT_BGRA]);

    joined.source.offer(every_look()).unwrap();

    let mut joined = joined.link();

    joined.until("the link to fail", |joined| {
        joined.consumer.link_failure.is_some()
    });

    assert!(joined.source.agreed().is_none());
    assert!(joined.given.is_none());
}

const NV12_FILM: Wanted = Wanted {
    pixel: Pixel::Nv12,
    colours: Some(Colours::FILM),
    takes_it_from_the_gpu: true,
};
const P010_FILM: Wanted = Wanted {
    pixel: Pixel::P010,
    colours: Some(Colours::FILM_IN_PQ),
    takes_it_from_the_gpu: true,
};

fn a_screen_with_films(is_hdr: bool, size: Size) -> Offer {
    let film = if is_hdr {
        (Pixel::P010, Colours::FILM_IN_PQ)
    } else {
        (Pixel::Nv12, Colours::FILM)
    };
    let mut offer = if is_hdr {
        every_look()
    } else {
        offer_of(&[PLAIN_LOOK])
    };

    let before_the_last = offer.looks.len() - 1;

    offer.size = size;

    for look in &mut offer.looks {
        look.modifiers = vec![TILED, LINEAR];
    }

    offer.looks.insert(
        before_the_last,
        Look {
            pixel: film.0,
            colours: film.1,
            modifiers: vec![TILED, LINEAR],
            is_in_memory: false,
        },
    );
    offer
}

fn a_film_for(is_hdr: bool, wanted: &[Wanted]) -> Joined {
    let wanted = wanted.iter().copied().map(wanted_format).collect();

    Joined::between(
        a_screen_with_films(is_hdr, SIZE),
        wanted,
        &[WANTS_A_HEADER, WANTS_DAMAGE],
    )
    .link()
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn a_program_that_takes_a_film_alone_gets_it_with_both_planes_described() {
    const CHROMA_SITE: u32 = 0x2000b;
    const LEFT: u32 = 2;

    for (is_hdr, wanted, planes) in [
        (false, NV12_FILM, [[0, 8192, 256], [8192, 4096, 256]]),
        (true, P010_FILM, [[0, 8192, 256], [8192, 4096, 256]]),
    ] {
        let mut joined = a_film_for(is_hdr, &[wanted]);
        let look = (wanted.pixel, wanted.colours.unwrap());

        joined.reaches(look);
        joined.until("a modifier of its own", |joined| {
            joined
                .consumer
                .agreed()
                .is_some_and(|agreed| agreed.modifiers == [TILED])
                && !joined.consumer.buffers.is_empty()
        });

        let format = joined.consumer.format.clone().unwrap();
        let at = joined.shows_one();
        let consumer = &joined.consumer;

        let buffer = &consumer.buffers[at];
        let told: Vec<_> = buffer
            .blocks
            .iter()
            .map(|block| [0, 4, 8].map(|word| block.chunk.word(word).unwrap()))
            .collect();

        assert_eq!(format.field(CHROMA_SITE).unwrap().pod, Pod::Id(LEFT));
        assert_eq!(told, planes);
        assert_ne!(buffer.blocks[0].memory, buffer.blocks[1].memory);

        for (block, [offset, length, _]) in buffer.blocks.iter().zip(planes) {
            assert_eq!(consumer.kinds[&block.memory], said::DMA_BUF);
            assert_eq!((block.offset, block.length), (0, offset + length));
        }
    }
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn both_planes_a_program_is_given_are_in_the_memory_that_was_written() {
    let mut joined = a_film_for(false, &[NV12_FILM]);

    joined.reaches((Pixel::Nv12, Colours::FILM));

    let at = joined.shows_one();
    let written = [0x1122_3344_u32, 0x5566_7788];
    let buffer = &joined.consumer.buffers[at];
    let seen = |block: &Block| {
        let offset = block.chunk.word(0).unwrap();
        let file = Rc::clone(&joined.consumer.memory[&block.memory]);

        Region::new(file, offset, 4).word(0).unwrap()
    };

    for (word, from) in written.into_iter().zip([0, 8192]) {
        joined.made[at]
            .write_all_at(&word.to_ne_bytes(), from)
            .unwrap();
    }

    assert_eq!([0, 1].map(|block| seen(&buffer.blocks[block])), written);
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn a_program_that_would_misread_a_film_is_never_given_it() {
    let silent = |wanted: Wanted| Wanted {
        colours: None,
        ..wanted
    };
    let in_another_matrix = Wanted {
        colours: Some(Colours {
            matrix: Matrix::Bt2020,
            ..Colours::FILM
        }),
        ..NV12_FILM
    };
    let in_memory = Wanted {
        takes_it_from_the_gpu: false,
        ..NV12_FILM
    };

    for (is_hdr, wanted) in [
        (false, silent(NV12_FILM)),
        (true, silent(P010_FILM)),
        (false, in_another_matrix),
        (false, in_memory),
    ] {
        let mut joined = a_film_for(is_hdr, &[wanted, SILENT_BGRX]);

        assert_eq!(joined.agreement(), PLAIN_LOOK);

        let mut joined = a_film_for(is_hdr, &[wanted]);

        joined.until("the link to fail", |joined| {
            joined.consumer.link_failure.is_some()
        });

        assert!(joined.given.is_none());
    }
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn a_program_that_takes_rgb_gets_what_it_got_before_there_were_films() {
    let from_the_gpu = |wanted: Wanted| Wanted {
        takes_it_from_the_gpu: true,
        ..wanted
    };

    for (is_hdr, wanted, look) in [
        (false, vec![SILENT_BGRX], PLAIN_LOOK),
        (false, vec![from_the_gpu(SILENT_BGRX)], PLAIN_LOOK),
        (true, vec![SILENT_BGRX], PLAIN_LOOK),
        (true, vec![PQ, SILENT_BGRX], PQ_LOOK),
        (true, vec![from_the_gpu(PQ), SILENT_BGRX], PQ_LOOK),
    ] {
        let mut joined = a_film_for(is_hdr, &wanted);

        joined.reaches(look);

        let at = joined.shows_one();
        let buffer = &joined.consumer.buffers[at];
        let stride = SIZE.width.unsigned_abs() * 4;

        assert_eq!(buffer.blocks.len(), 1);
        assert_eq!(
            [0, 4, 8].map(|word| buffer.chunk.word(word).unwrap()),
            [0, stride * SIZE.height.unsigned_abs(), stride]
        );
        assert_eq!(buffer.blocks[0].offset, 0);
        assert_eq!(buffer.blocks[0].length, stride * SIZE.height.unsigned_abs());
    }
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn who_takes_both_gets_what_its_own_list_names_first() {
    let film = (Pixel::Nv12, Colours::FILM);

    for (wanted, look) in [
        ([NV12_FILM, SILENT_BGRX], film),
        ([SILENT_BGRX, NV12_FILM], PLAIN_LOOK),
    ] {
        let mut joined = a_film_for(false, &wanted);

        joined.reaches(look);
    }
}

fn either_in_one_format(pixels: [Pixel; 2], names_its_colours: bool) -> Pod {
    const PIXEL: u32 = 0x20001;
    const RANGE: u32 = 0x2000c;
    const MATRIX: u32 = 0x2000d;

    let any = |numbers: &[u32]| {
        let first = numbers.first().into_iter();

        Pod::Choice(
            How::Any,
            first.chain(numbers).copied().map(Pod::Id).collect(),
        )
    };
    let wanted = Wanted {
        colours: None,
        ..NV12_FILM
    };
    let Pod::Object {
        kind,
        id,
        mut fields,
    } = wanted_format(wanted)
    else {
        panic!("a format is an object");
    };

    fields.retain(|field| field.key != PIXEL);
    fields.push(Field::new(PIXEL, any(&pixels.map(Pixel::number))));

    if names_its_colours {
        fields.push(Field::new(RANGE, any(&[2, 1])));
        fields.push(Field::new(MATRIX, any(&[3, 1])));
    }

    Pod::Object { kind, id, fields }
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn who_takes_either_in_one_format_gets_a_film_only_if_it_names_how_films_are_written() {
    for (names_its_colours, look) in [(true, (Pixel::Nv12, Colours::FILM)), (false, PLAIN_LOOK)] {
        for pixels in [[Pixel::Nv12, Pixel::Bgrx], [Pixel::Bgrx, Pixel::Nv12]] {
            let mut joined = Joined::between(
                a_screen_with_films(false, SIZE),
                vec![either_in_one_format(pixels, names_its_colours)],
                &[],
            )
            .link();

            joined.reaches(look);
        }
    }
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn a_film_of_an_odd_picture_is_even_and_what_changed_in_it_too() {
    let odd = Size {
        width: 65,
        height: 33,
    };
    let mut joined = Joined::between(
        a_screen_with_films(false, odd),
        vec![wanted_format(NV12_FILM)],
        &[WANTS_A_HEADER, WANTS_DAMAGE],
    )
    .link();

    joined.reaches((Pixel::Nv12, Colours::FILM));

    assert_eq!(joined.given.as_ref().map(|of| of.size), Some(SIZE));
    assert_eq!(joined.damage_of_what_is_shown(), [WHOLE]);

    joined
        .source
        .changed(&[Rect::new(5, 7, 1, 1), Rect::new(60, 30, 5, 3)]);

    assert_eq!(
        joined.damage_of_what_is_shown(),
        [Rect::new(4, 6, 4, 2), Rect::new(60, 30, 4, 2)]
    );
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn a_film_for_an_encoder_goes_on_in_pq_when_hdr_comes() {
    let mut joined = a_film_for(false, &[P010_FILM, NV12_FILM]);

    joined.reaches((Pixel::Nv12, Colours::FILM));

    let before = joined.shows();

    joined
        .source
        .offer(a_screen_with_films(true, SIZE))
        .unwrap();
    joined.reaches((Pixel::P010, Colours::FILM_IN_PQ));

    assert_later(before, joined.shows());
}
