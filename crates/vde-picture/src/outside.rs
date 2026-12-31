use std::{
    env,
    ffi::OsStr,
    fs::{self, File},
    io::{self, IoSlice, IoSliceMut, Read, Seek, Write},
    mem::MaybeUninit,
    os::{
        fd::{AsFd, OwnedFd},
        unix::{net::UnixStream, process::CommandExt},
    },
    path::Path,
    process::{Command, ExitCode, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use parking_lot::Mutex;
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{MemfdFlags, memfd_create},
    io::Errno,
    net::{
        RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer,
        SendAncillaryMessage, SendFlags, recvmsg, sendmsg,
    },
    process::{
        Pid, PidfdFlags, Resource, Rlimit, Signal, nice, pidfd_open, pidfd_send_signal, setrlimit,
    },
};
use vde_core::{Pixels, Size, covering};

use crate::{
    bounds::may_only_reckon,
    error::{Error, Result},
    preview::{Small, first_in, preview_in},
    raw::{MOST_CARRIED, Place, raw_in},
    read::{MOST_BYTES, decoded, opened, whole},
    round::in_a_circle,
    turn::Turn,
};

const ASKED: &str = "--makes-pictures-small";
const NAMED: &str = "vde-pictures";
const LARGEST_SIDE: u32 = 4096;

static CAN_BE_STARTED_ANEW: AtomicBool = AtomicBool::new(false);
static AT_REST: Mutex<Vec<Hand>> = Mutex::new(Vec::new());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    Round,
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Whole { is_far_away: bool },
    Cut(Cut),
    Carried,
    First,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Order {
    shape: Shape,
    side: u32,
    length: u64,
}

#[derive(Debug)]
struct Hand {
    talk: UnixStream,
    process: OwnedFd,
}

impl Drop for Hand {
    fn drop(&mut self) {
        let _ = pidfd_send_signal(&self.process, Signal::KILL);
    }
}

impl Cut {
    fn made_of(self, pixels: &Pixels, side: u32) -> Pixels {
        let small = covering(pixels, square(side));

        match self {
            Self::Round => in_a_circle(small),
            Self::Square => small,
        }
    }
}

impl Order {
    const LENGTH: usize = 16;

    fn written(self) -> [u8; Self::LENGTH] {
        let shape = match self.shape {
            Shape::Whole { is_far_away: false } => 0,
            Shape::Whole { is_far_away: true } => 1,
            Shape::Cut(Cut::Round) => 2,
            Shape::Cut(Cut::Square) => 3,
            Shape::Carried => 4,
            Shape::First => 5,
        };
        let mut written = [0; Self::LENGTH];

        written[0] = shape;
        written[4..8].copy_from_slice(&self.side.to_ne_bytes());
        written[8..].copy_from_slice(&self.length.to_ne_bytes());
        written
    }

    fn read(written: &[u8; Self::LENGTH]) -> Option<Self> {
        let [shape, _, _, _, side @ .., _, _, _, _, _, _, _, _] = *written;
        let [_, _, _, _, _, _, _, _, length @ ..] = *written;

        Some(Self {
            shape: match shape {
                0 => Shape::Whole { is_far_away: false },
                1 => Shape::Whole { is_far_away: true },
                2 => Shape::Cut(Cut::Round),
                3 => Shape::Cut(Cut::Square),
                4 => Shape::Carried,
                5 => Shape::First,
                _ => return None,
            },
            side: u32::from_ne_bytes(side),
            length: u64::from_ne_bytes(length),
        })
    }

    fn made_of(self, file: File, path: &Path) -> Result<Small> {
        match self.shape {
            Shape::Whole { is_far_away } => {
                preview_in(file, self.length, path, self.side, is_far_away)
            }

            Shape::Cut(cut) => {
                let bytes = whole(file, path, self.length, MOST_BYTES)?;

                let decoded = decoded(&bytes, self.side)?;

                Ok(Small {
                    whole: decoded.size,
                    pixels: cut.made_of(&decoded, self.side),
                })
            }

            Shape::Carried => Err(Error::Unknown),
            Shape::First => first_in(file, path, self.side),
        }
    }

    fn could_have_made(self, size: Size) -> bool {
        let fits = |length: i32| (1..=self.side.cast_signed()).contains(&length);

        match self.shape {
            Shape::Whole { .. } | Shape::First => fits(size.width) && fits(size.height),
            Shape::Cut(_) => size == square(self.side),
            Shape::Carried => false,
        }
    }
}

impl Hand {
    fn begins(mut program: Command) -> io::Result<Self> {
        let (talk, theirs) = UnixStream::pair()?;
        let mut child = program
            .env_clear()
            .current_dir("/")
            .stdin(OwnedFd::from(theirs))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let process = pidfd_open(Pid::from_child(&child), PidfdFlags::empty());

        if process.is_err() {
            let _ = child.kill();
        }

        thread::spawn(move || child.wait());

        Ok(Self {
            talk,
            process: process?,
        })
    }

    fn is_there(&self) -> bool {
        let now = Timespec::default();

        matches!(
            poll(&mut [PollFd::new(&self.process, PollFlags::IN)], Some(&now)),
            Ok(0)
        )
    }
}

pub fn makes_pictures_small() -> Option<ExitCode> {
    if env::args_os()
        .nth(1)
        .is_none_or(|said| said != OsStr::new(ASKED))
    {
        CAN_BE_STARTED_ANEW.store(true, Ordering::Relaxed);
        return None;
    }

    Some(vde_core::outcome("pictures made small", made_until_left()))
}

fn made_until_left() -> Result<()> {
    let failed = |source| Error::NoHelper { source };
    let talk = io::stdin().as_fd().try_clone_to_owned().map_err(failed)?;

    let _ = fs::write("/proc/self/comm", NAMED);

    is_held_back().map_err(failed)?;
    may_only_reckon()?;
    serve(&mut File::from(talk)).map_err(failed)
}

fn is_held_back() -> io::Result<()> {
    const BEHIND_WHAT_IS_SEEN: i32 = 5;
    const MEMORY: u64 = 2 << 30;
    const SECONDS_IN_ALL: u64 = 120;

    let _ = nice(BEHIND_WHAT_IS_SEEN);

    for (resource, most) in [
        (Resource::As, MEMORY),
        (Resource::Cpu, SECONDS_IN_ALL),
        (Resource::Core, 0),
        (Resource::Fsize, 0),
    ] {
        setrlimit(
            resource,
            Rlimit {
                current: Some(most),
                maximum: Some(most),
            },
        )?;
    }

    Ok(())
}

fn serve(talk: &mut File) -> io::Result<()> {
    const RESTS_FOR: Timespec = Timespec {
        tv_sec: 10,
        tv_nsec: 0,
    };

    loop {
        match poll(&mut [PollFd::new(&*talk, PollFlags::IN)], Some(&RESTS_FOR)) {
            Ok(0) => return Ok(()),
            Ok(_) => {}
            Err(Errno::INTR) => continue,
            Err(errno) => return Err(errno.into()),
        }

        let Some((order, file)) = taken(talk)? else {
            return Ok(());
        };

        if order.shape == Shape::Carried {
            let mut file = file;

            talk.write_all(&said_of_a_place(place_in(&mut file)))?;
            continue;
        }

        match order.made_of(file, Path::new("")) {
            Ok(made) => {
                talk.write_all(&said_of(made.pixels.size, made.whole))?;
                talk.write_all(&made.pixels.bytes)?;
            }

            Err(_) => talk.write_all(&said_of(Size::default(), Size::default()))?,
        }
    }
}

fn asked(
    talk: &UnixStream,
    order: Order,
    file: &File,
    until: Instant,
) -> io::Result<Option<Small>> {
    hand_over(talk, &order.written(), file)?;

    let mut told = [0; 16];

    hears(talk, &mut told, until)?;

    let [size, whole] = sizes_in(told);

    if size == Size::default() {
        return Ok(None);
    }

    if !order.could_have_made(size) || whole.width < 1 || whole.height < 1 {
        return Err(io::ErrorKind::InvalidData.into());
    }

    let mut bytes = vec![0; size.width as usize * size.height as usize * Pixels::BYTES_OF_ONE];

    hears(talk, &mut bytes, until)?;

    Ok(Some(Small {
        pixels: Pixels { size, bytes },
        whole,
    }))
}

fn asked_where(
    talk: &UnixStream,
    order: Order,
    file: &File,
    until: Instant,
) -> io::Result<Option<Option<Place>>> {
    hand_over(talk, &order.written(), file)?;

    let mut told = [0; 16];

    hears(talk, &mut told, until)?;
    place_told(told, order.length).map(Some)
}

fn place_in(file: &mut File) -> Option<Place> {
    raw_in(file)?.largest()
}

fn said_of_a_place(place: Option<Place>) -> [u8; 16] {
    let mut said = [0; 16];

    if let Some(Place { at, length, turn }) = place {
        said[..8].copy_from_slice(&at.to_ne_bytes());
        said[8..12].copy_from_slice(&u32::try_from(length).unwrap_or_default().to_ne_bytes());
        said[12..].copy_from_slice(&u32::from(turn.orientation()).to_ne_bytes());
    }

    said
}

fn place_told(told: [u8; 16], file_length: u64) -> io::Result<Option<Place>> {
    let [at @ .., _, _, _, _, _, _, _, _] = told;
    let [_, _, _, _, _, _, _, _, length @ .., _, _, _, _] = told;
    let [.., a, b, c, d] = told;

    let (at, length) = (
        u64::from_ne_bytes(at),
        u64::from(u32::from_ne_bytes(length)),
    );
    let orientation = u32::from_ne_bytes([a, b, c, d]);

    if length == 0 {
        return Ok(None);
    }

    let lies_within = at
        .checked_add(length)
        .is_some_and(|ends| ends <= file_length);

    if !lies_within || length > MOST_CARRIED || !(1..=8).contains(&orientation) {
        return Err(io::ErrorKind::InvalidData.into());
    }

    Ok(Some(Place {
        at,
        length,
        turn: Turn::of(orientation),
    }))
}

fn hears(mut talk: &UnixStream, mut into: &mut [u8], until: Instant) -> io::Result<()> {
    while !into.is_empty() {
        let left = until.saturating_duration_since(Instant::now());

        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }

        talk.set_read_timeout(Some(left))?;

        match talk.read(into) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(length) => into = &mut into[length..],
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }

    Ok(())
}

fn said_of(size: Size, whole: Size) -> [u8; 16] {
    let mut said = [0; 16];

    for (length, into) in [size.width, size.height, whole.width, whole.height]
        .into_iter()
        .zip(said.as_chunks_mut::<4>().0)
    {
        *into = length.to_ne_bytes();
    }

    said
}

fn sizes_in(said: [u8; 16]) -> [Size; 2] {
    let length = |place: usize| i32::from_ne_bytes(said.as_chunks::<4>().0[place]);

    [0, 2].map(|place| Size {
        width: length(place),
        height: length(place + 1),
    })
}

fn hand_over(talk: &UnixStream, order: &[u8], file: &File) -> io::Result<()> {
    let files = [file.as_fd()];
    let mut room = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut beside = SendAncillaryBuffer::new(&mut room);

    beside.push(SendAncillaryMessage::ScmRights(&files));

    let sent = sendmsg(
        talk,
        &[IoSlice::new(order)],
        &mut beside,
        SendFlags::NOSIGNAL,
    )?;

    if sent == order.len() {
        Ok(())
    } else {
        Err(io::ErrorKind::WriteZero.into())
    }
}

fn taken(talk: &File) -> io::Result<Option<(Order, File)>> {
    let mut written = [0; Order::LENGTH];
    let mut room = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut beside = RecvAncillaryBuffer::new(&mut room);

    let heard = recvmsg(
        talk,
        &mut [IoSliceMut::new(&mut written)],
        &mut beside,
        RecvFlags::CMSG_CLOEXEC,
    )?;
    let file = beside.drain().find_map(|message| match message {
        RecvAncillaryMessage::ScmRights(mut files) => files.next(),
        _ => None,
    });

    if heard.bytes == 0 {
        return Ok(None);
    }

    if heard.bytes != written.len() {
        return Err(io::ErrorKind::InvalidData.into());
    }

    Order::read(&written)
        .zip(file.map(File::from))
        .map(Some)
        .ok_or_else(|| io::ErrorKind::InvalidData.into())
}

pub(crate) fn carried_picture(path: &Path, file: &File, length: u64) -> Result<Option<Place>> {
    let given = || {
        let file = file.try_clone().map_err(|source| Error::Read {
            path: path.to_path_buf(),
            source,
        })?;

        Ok((
            Order {
                shape: Shape::Carried,
                side: 0,
                length,
            },
            file,
        ))
    };

    if CAN_BE_STARTED_ANEW.load(Ordering::Relaxed) {
        made_by(this_program, path, given, asked_where)
    } else {
        Ok(place_in(&mut given()?.1))
    }
}

pub fn made_small_outside(path: &Path, side: u32, cut: Cut) -> Result<Pixels> {
    made(path, side, Shape::Cut(cut)).map(|small| small.pixels)
}

pub fn preview(path: &Path, side: u32, is_far_away: bool) -> Result<Pixels> {
    made(path, side, Shape::Whole { is_far_away }).map(|small| small.pixels)
}

pub fn first_preview(path: &Path, side: u32) -> Result<Pixels> {
    made(path, side, Shape::First).map(|small| small.pixels)
}

pub fn preview_of(bytes: &[u8], path: &Path, side: u32) -> Result<Pixels> {
    small_of(bytes, path, side).map(|small| small.pixels)
}

pub fn made_small(bytes: &[u8], side: u32) -> Result<Small> {
    small_of(bytes, Path::new(""), side)
}

fn small_of(bytes: &[u8], path: &Path, side: u32) -> Result<Small> {
    let not_kept = |source| Error::NoHelper { source };
    let held =
        memfd_create("a picture", MemfdFlags::CLOEXEC).map_err(|errno| not_kept(errno.into()))?;
    let mut held = File::from(held);

    held.write_all(bytes).map_err(not_kept)?;

    made_from(path, side, Shape::Whole { is_far_away: false }, || {
        let mut held = held.try_clone().map_err(not_kept)?;

        held.rewind().map_err(not_kept)?;
        Ok((held, bytes.len() as u64))
    })
}

fn made(path: &Path, side: u32, shape: Shape) -> Result<Small> {
    made_from(path, side, shape, || opened(path))
}

fn made_from(
    path: &Path,
    side: u32,
    shape: Shape,
    opened: impl Fn() -> Result<(File, u64)>,
) -> Result<Small> {
    let side = side.clamp(1, LARGEST_SIDE);
    let given = || {
        let (file, length) = opened()?;

        Ok((
            Order {
                shape,
                side,
                length,
            },
            file,
        ))
    };

    if CAN_BE_STARTED_ANEW.load(Ordering::Relaxed) {
        made_by(this_program, path, given, asked)
    } else {
        let (order, file) = given()?;

        order.made_of(file, path)
    }
}

fn this_program() -> Command {
    let mut program = Command::new("/proc/self/exe");

    program.arg0(NAMED).arg(ASKED);
    program
}

fn made_by<T>(
    program: impl Fn() -> Command,
    path: &Path,
    given: impl Fn() -> Result<(Order, File)>,
    asked: impl Fn(&UnixStream, Order, &File, Instant) -> io::Result<Option<T>>,
) -> Result<T> {
    const PATIENCE: Duration = Duration::from_secs(20);

    let not_made = || Error::NotMadeSmall {
        path: path.to_path_buf(),
    };
    let asks = |hand: &Hand| {
        let (order, file) = given()?;

        Ok::<_, Error>(asked(&hand.talk, order, &file, Instant::now() + PATIENCE))
    };

    if let Some(hand) = one_at_rest() {
        match asks(&hand)? {
            Ok(made) => {
                AT_REST.lock().push(hand);
                return made.ok_or_else(not_made);
            }

            Err(error) if error.kind() == io::ErrorKind::TimedOut => return Err(not_made()),
            Err(_) => {}
        }
    }

    let hand = Hand::begins(program()).map_err(|source| Error::NoHelper { source })?;
    let made = asks(&hand)?.map_err(|_| not_made())?;

    AT_REST.lock().push(hand);
    made.ok_or_else(not_made)
}

fn one_at_rest() -> Option<Hand> {
    let mut at_rest = AT_REST.lock();

    at_rest.retain(Hand::is_there);
    at_rest.pop()
}

fn square(side: u32) -> Size {
    let across = side.min(LARGEST_SIDE).cast_signed();

    Size {
        width: across,
        height: across,
    }
}

#[cfg(test)]
mod tests {
    use std::{
        env,
        fs::{self, File},
        net::Shutdown,
        os::unix::net::UnixStream,
        path::{Path, PathBuf},
        process::{self, Command},
        thread,
        time::{Duration, Instant},
    };

    use vde_core::{Pixels, Size};

    use super::{
        AT_REST, Cut, Order, Shape, Small, asked, asked_where, made_by, made_until_left, opened,
        place_told, said_of_a_place, serve,
    };
    use crate::{
        bounds::may_only_reckon,
        error::Error,
        raw::{MOST_CARRIED, Place, tests::a_raw_file},
        turn::Turn,
        written::{Format, write_a_png},
    };

    const PATIENCE: Duration = Duration::from_secs(20);

    fn folder(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("vde-picture-outside-{name}-{}", process::id()));

        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn red() -> Pixels {
        Pixels {
            size: Size {
                width: 40,
                height: 20,
            },
            bytes: [0, 0, 255, 255].repeat(40 * 20),
        }
    }

    fn large() -> Pixels {
        let size = Size {
            width: 2400,
            height: 1600,
        };

        Pixels {
            size,
            bytes: [0, 0, 255, 255].repeat(2400 * 1600),
        }
    }

    fn order(shape: Shape, side: u32, length: u64) -> Order {
        Order {
            shape,
            side,
            length,
        }
    }

    fn told_by(told: &'static [u8], order: Order) -> std::io::Result<Option<Small>> {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let file = File::open("/dev/null").unwrap();

        let held = thread::spawn(move || {
            use std::io::Write;

            (&theirs).write_all(told).unwrap();
            theirs.shutdown(Shutdown::Write).unwrap();
            theirs
        });

        let answered = asked(&ours, order, &file, Instant::now() + PATIENCE);

        drop(held.join().unwrap());
        answered
    }

    #[test]
    fn a_picture_is_cut_to_a_square_or_a_circle() {
        let square = Cut::Square.made_of(&red(), 8);
        let round = Cut::Round.made_of(&red(), 8);

        assert_eq!(square.bytes, [0, 0, 255, 255].repeat(8 * 8));
        assert_eq!(round.bytes[..4], [0, 0, 0, 0]);
        assert_eq!(round.bytes[4 * (8 * 4 + 4)..][..4], [0, 0, 255, 255]);
    }

    #[test]
    fn an_order_is_read_as_it_was_written() {
        for shape in [
            Shape::Whole { is_far_away: false },
            Shape::Whole { is_far_away: true },
            Shape::Cut(Cut::Round),
            Shape::Cut(Cut::Square),
            Shape::Carried,
            Shape::First,
        ] {
            let order = order(shape, 0x0102_0304, 0x0102_0304_0506_0708);

            assert_eq!(Order::read(&order.written()), Some(order));
        }

        assert_eq!(Order::read(&[9; Order::LENGTH]), None);
    }

    #[test]
    fn every_kind_of_picture_is_decoded_by_who_may_open_nothing() {
        const SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='20'><rect width='40' height='20' fill='red'/></svg>";

        let folder = folder("kinds");
        let pictures = [
            ("png", Some(Format::Png)),
            ("jpeg", Some(Format::Jpeg)),
            ("webp", Some(Format::WebP)),
            ("svg", None),
        ]
        .map(|(name, format)| {
            let path = folder.join(name);

            match format {
                Some(format) => fs::write(&path, format.encoded(&large()).unwrap()).unwrap(),
                None => fs::write(&path, SVG).unwrap(),
            }

            path
        });
        let (ours, theirs) = UnixStream::pair().unwrap();
        let secret = folder.join("svg");
        let held = thread::spawn(move || {
            let mut talk = File::from(std::os::fd::OwnedFd::from(theirs));

            may_only_reckon().unwrap();

            let is_shut_out = File::open(secret).is_err()
                && Command::new("/bin/true").spawn().is_err()
                && std::net::TcpStream::connect("127.0.0.1:1")
                    .is_err_and(|error| error.kind() == std::io::ErrorKind::PermissionDenied);

            serve(&mut talk).unwrap();
            is_shut_out
        });

        for path in &pictures {
            let (file, length) = opened(path).unwrap();
            let made = asked(
                &ours,
                order(Shape::Whole { is_far_away: false }, 20, length),
                &file,
                Instant::now() + PATIENCE,
            )
            .unwrap()
            .unwrap_or_else(|| panic!("{}", path.display()));

            let whole = if *path == pictures[3] {
                (20, 10)
            } else {
                (2400, 1600)
            };

            assert_eq!(made.pixels.size.width, 20, "{}", path.display());
            assert_eq!((made.whole.width, made.whole.height), whole);
            assert!(
                made.pixels.bytes[2] > 240 && made.pixels.bytes[0] < 16,
                "{}",
                path.display()
            );
        }

        drop(ours);

        assert!(held.join().unwrap());

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn where_a_raw_file_carries_its_picture_is_found_by_who_may_open_nothing() {
        let folder = folder("raw");
        let (raw, plain) = (folder.join("raw"), folder.join("plain"));

        fs::write(&raw, a_raw_file()).unwrap();
        fs::write(&plain, "no picture").unwrap();

        let (ours, theirs) = UnixStream::pair().unwrap();
        let held = thread::spawn(move || {
            let mut talk = File::from(std::os::fd::OwnedFd::from(theirs));

            may_only_reckon().unwrap();
            serve(&mut talk).unwrap();
        });
        let found = |path: &Path, shape| {
            let (file, length) = opened(path).unwrap();

            (file, order(shape, 64, length))
        };

        let (file, wanted) = found(&raw, Shape::Carried);
        let place = asked_where(&ours, wanted, &file, Instant::now() + PATIENCE)
            .unwrap()
            .unwrap()
            .unwrap();

        let (file, wanted) = found(&plain, Shape::Carried);
        let nowhere = asked_where(&ours, wanted, &file, Instant::now() + PATIENCE).unwrap();

        let (file, wanted) = found(&raw, Shape::Whole { is_far_away: false });
        let small = asked(&ours, wanted, &file, Instant::now() + PATIENCE)
            .unwrap()
            .unwrap();

        drop(ours);
        held.join().unwrap();

        let bytes = fs::read(&raw).unwrap();

        fs::remove_dir_all(folder).unwrap();

        assert_eq!(bytes[place.at as usize..][..3], [0xff, 0xd8, 0xff]);
        assert_eq!(place.turn, Turn::of(6));
        assert_eq!(nowhere, Some(None));
        assert_eq!(
            (small.pixels.size.width, small.pixels.size.height),
            (48, 64)
        );
    }

    #[test]
    fn a_place_outside_the_file_is_not_believed() {
        let said = |at, length| {
            said_of_a_place(Some(Place {
                at,
                length,
                turn: Turn::default(),
            }))
        };

        assert!(place_told(said(8, 12), 20).unwrap().is_some());
        assert!(place_told(said(9, 12), 20).is_err());
        assert!(place_told(said(u64::MAX, 12), 20).is_err());
        assert!(place_told(said(0, MOST_CARRIED + 1), u64::MAX).is_err());
        assert!(place_told([0; 16], 20).unwrap().is_none());
    }

    #[test]
    fn no_more_is_believed_than_was_asked_for() {
        const FOUR_BY_FOUR: [u8; 80] = {
            let mut told = [7; 80];
            let mut place = 0;

            while place < 16 {
                told[place] = 0;
                place += 1;
            }

            told[0] = 4;
            told[4] = 4;
            told[8] = 90;
            told[12] = 60;
            told
        };

        let square = |side| order(Shape::Cut(Cut::Square), side, 1);
        let whole = |side| order(Shape::Whole { is_far_away: false }, side, 1);

        let small = told_by(&FOUR_BY_FOUR, square(4)).unwrap().unwrap();

        assert_eq!(small.pixels.bytes, [7; 64]);
        assert_eq!((small.whole.width, small.whole.height), (90, 60));
        assert!(told_by(&FOUR_BY_FOUR, whole(9)).unwrap().is_some());
        assert!(told_by(&[0; 16], square(4)).unwrap().is_none());
        assert!(told_by(&FOUR_BY_FOUR, square(5)).is_err());
        assert!(told_by(&FOUR_BY_FOUR, whole(3)).is_err());
        assert!(told_by(&FOUR_BY_FOUR[..79], square(4)).is_err());
        assert!(told_by(&[0xff; 80], whole(4)).is_err());
    }

    #[test]
    fn one_process_makes_many_pictures_and_another_takes_the_place_of_one_that_ends() {
        let folder = folder("many");
        let (good, bad) = (folder.join("good"), folder.join("bad"));

        write_a_png(&large(), File::create(&good).unwrap()).unwrap();
        fs::write(&bad, "no picture").unwrap();

        let helper = || {
            let mut program = Command::new("/proc/self/exe");

            program.args([
                "--ignored",
                "--exact",
                "outside::tests::pictures_are_made_small_here_for_the_test_above",
            ]);
            program
        };
        let made = |path: &Path| {
            made_by(
                helper,
                path,
                || {
                    let (file, length) = opened(path)?;

                    Ok((order(Shape::Cut(Cut::Square), 8, length), file))
                },
                asked,
            )
        };
        let at_rest = || AT_REST.lock().iter().map(process_of).collect::<Vec<_>>();

        assert_eq!(made(&good).unwrap().pixels.size.width, 8);

        let first = at_rest();

        assert!(matches!(made(&bad), Err(Error::NotMadeSmall { .. })));
        assert_eq!(made(&good).unwrap().pixels.size.width, 8);
        assert_eq!(at_rest(), first);
        assert_eq!(first.len(), 1);

        let _ = rustix::process::pidfd_send_signal(
            &AT_REST.lock()[0].process,
            rustix::process::Signal::KILL,
        );

        assert_eq!(made(&good).unwrap().pixels.size.width, 8);
        assert_ne!(at_rest(), first);

        AT_REST.lock().clear();
        fs::remove_dir_all(folder).unwrap();
    }

    fn process_of(hand: &super::Hand) -> String {
        use std::os::fd::AsRawFd;

        let about = format!("/proc/self/fdinfo/{}", hand.process.as_raw_fd());

        fs::read_to_string(about).unwrap()
    }

    #[test]
    #[ignore = "only the test above starts it"]
    fn pictures_are_made_small_here_for_the_test_above() {
        if rustix::net::sockopt::socket_type(std::io::stdin()).is_ok() {
            made_until_left().unwrap();
        }
    }
}
