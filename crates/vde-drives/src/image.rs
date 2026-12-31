use std::{
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::FileExt,
    path::{Path, PathBuf},
    process,
    sync::mpsc::{Receiver, SyncSender, channel, sync_channel},
    thread,
};

use rustix::{
    fs::{Advice, OFlags, fadvise, fdatasync},
    io::Errno,
};
use vde_packing::{Watching, poured_from};
use zbus::{Connection, OwnedObjectPath, block_on};

use crate::{
    deed::closed,
    disk::{Disk, Part},
    error::{Error, Result},
    objects::{BLOCK, Options, asked_of, device_opened},
};

const PIECE: usize = 4 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Saved {
    pub unreadable: u64,
}

struct Device<'a> {
    bus: Connection,
    block: &'a OwnedObjectPath,
    path: &'a Path,
    size: u64,
}

struct Half(PathBuf);

struct Written {
    size: usize,
    bytes: Vec<u8>,
}

enum Fault {
    Stopped,
    Read(io::Error),
    Write(io::Error),
}

impl Disk {
    pub fn save(&self, into: &Path, watching: &dyn Watching) -> Result<Saved> {
        Device::of(&self.block, &self.device, self.size, &self.parts())?.save(into, watching)
    }

    pub fn write(&self, from: &Path, watching: &dyn Watching) -> Result<()> {
        Device::of(&self.block, &self.device, self.size, &self.parts())?.write(from, watching)
    }
}

impl Part {
    pub fn save(&self, into: &Path, watching: &dyn Watching) -> Result<Saved> {
        Device::of(&self.block, &self.device, self.size, &[self])?.save(into, watching)
    }
}

impl<'a> Device<'a> {
    fn of(block: &'a OwnedObjectPath, path: &'a Path, size: u64, parts: &[&Part]) -> Result<Self> {
        let bus = block_on(Connection::system())?;

        if let Some(part) = parts.iter().find(|part| part.is_of_the_machine()) {
            return Err(Error::OfTheMachine {
                device: part.device.clone(),
            });
        }

        for part in parts {
            block_on(closed(&bus, part))?;
        }

        Ok(Self {
            bus,
            block,
            path,
            size,
        })
    }

    fn save(&self, into: &Path, watching: &dyn Watching) -> Result<Saved> {
        let source = device_opened(&self.bus, self.block, "r", OFlags::EXCL)?;
        let half = Half(half_beside(into));
        let failed = |source| Error::Write {
            path: into.to_path_buf(),
            source,
        };

        let image = File::create_new(&half.0).map_err(failed)?;

        watching.expect(self.size);

        let saved = saved(&source, self.size, &image, watching).map_err(|fault| match fault {
            Fault::Stopped => Error::Stopped,
            Fault::Write(source) => failed(source),

            Fault::Read(source) => Error::Read {
                path: self.path.to_path_buf(),
                source,
            },
        })?;

        image.sync_all().map_err(failed)?;
        fs::rename(&half.0, into).map_err(failed)?;
        Ok(saved)
    }

    fn write(&self, from: &Path, watching: &dyn Watching) -> Result<()> {
        let unread = |source| Error::Read {
            path: from.to_path_buf(),
            source,
        };
        let weighs = fs::metadata(from).map_err(unread)?.len();
        let mut image = poured_from(from, watching)?;
        let target = device_opened(&self.bus, self.block, "rw", OFlags::EXCL)?;

        watching.expect(weighs.saturating_mul(2));

        let length =
            poured(&mut *image, &target, watching).map_err(|fault| self.explained(fault, from))?;

        drop(image);

        let _ = fadvise(&target, 0, None, Advice::DontNeed);
        let mut again = poured_from(from, watching)?;

        self.is_the_same(&mut *again, (&target, length), from, watching)?;
        drop(target);
        block_on(asked_of(
            &self.bus,
            self.block,
            (BLOCK, "Rescan"),
            &(Options::new(),),
        ))?;
        Ok(())
    }

    fn is_the_same(
        &self,
        image: &mut dyn Read,
        (target, length): (&File, u64),
        from: &Path,
        watching: &dyn Watching,
    ) -> Result<()> {
        let (mut wanted, mut there) = (vec![0; PIECE], vec![0; PIECE]);
        let mut at = 0;

        while at < length {
            if watching.is_stopped() {
                return Err(Error::Stopped);
            }

            let read = filled(image, &mut wanted)
                .map_err(|source| self.explained(Fault::Read(source), from))?;
            let there = &mut there[..read];

            target
                .read_exact_at(there, at)
                .map_err(|source| Error::Read {
                    path: self.path.to_path_buf(),
                    source,
                })?;

            let differs = wanted[..read]
                .iter()
                .zip(&*there)
                .position(|(wanted, there)| wanted != there);

            if let Some(differs) = differs {
                return Err(Error::Differs {
                    device: self.path.to_path_buf(),
                    at: at + differs as u64,
                });
            }

            if read == 0 {
                break;
            }

            at += read as u64;
        }

        Ok(())
    }

    fn explained(&self, fault: Fault, from: &Path) -> Error {
        const NO_ROOM: i32 = Errno::NOSPC.raw_os_error();

        match fault {
            Fault::Stopped => Error::Stopped,

            Fault::Read(source) => Error::Read {
                path: from.to_path_buf(),
                source,
            },

            Fault::Write(source) if source.raw_os_error() == Some(NO_ROOM) => Error::TooLarge {
                path: from.to_path_buf(),
                drive: self.size,
            },

            Fault::Write(source) => Error::Write {
                path: self.path.to_path_buf(),
                source,
            },
        }
    }
}

impl Drop for Half {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn half_beside(into: &Path) -> PathBuf {
    into.with_file_name(format!(".vde-part-{}-0", process::id()))
}

fn saved(
    source: &File,
    size: u64,
    image: &File,
    watching: &dyn Watching,
) -> std::result::Result<Saved, Fault> {
    let mut held = vec![0; PIECE];
    let mut saved = Saved::default();
    let mut at = 0;

    while at < size {
        if watching.is_stopped() {
            return Err(Fault::Stopped);
        }

        let want = usize::try_from(size - at).unwrap_or(PIECE).min(PIECE);
        let held = &mut held[..want];

        if source.read_exact_at(held, at).is_err() {
            saved.unreadable += read_around_what_is_broken(source, held, at)?;
        }

        if held.iter().any(|byte| *byte != 0) {
            image.write_all_at(held, at).map_err(Fault::Write)?;
        }

        at += want as u64;
        watching.advance(want as u64);
    }

    image.set_len(size).map_err(Fault::Write)?;
    Ok(saved)
}

fn read_around_what_is_broken(
    source: &File,
    held: &mut [u8],
    at: u64,
) -> std::result::Result<u64, Fault> {
    const SECTOR: usize = 4096;

    let mut unreadable = 0;

    for (number, sector) in held.chunks_mut(SECTOR).enumerate() {
        let from = at + (number * SECTOR) as u64;

        match source.read_exact_at(sector, from) {
            Ok(()) => {}

            Err(error) if error.raw_os_error() == Some(Errno::IO.raw_os_error()) => {
                sector.fill(0);
                unreadable += sector.len() as u64;
            }

            Err(error) => return Err(Fault::Read(error)),
        }
    }

    Ok(unreadable)
}

fn poured(
    image: &mut dyn Read,
    target: &File,
    watching: &dyn Watching,
) -> std::result::Result<u64, Fault> {
    const AHEAD: usize = 3;

    let (full, filled_ones) = sync_channel::<Written>(AHEAD);
    let (empty, emptied) = channel::<Vec<u8>>();

    for _ in 0..=AHEAD {
        let _ = empty.send(vec![0; PIECE]);
    }

    thread::scope(|both| {
        let writes = both.spawn(move || put_down(&filled_ones, &empty, target));
        let read = read_ahead(image, &full, &emptied, watching);

        drop(full);

        let written = writes.join().expect("the writing thread ends");

        match (read, written) {
            (Err(fault), _) => Err(fault),
            (Ok(length), Ok(())) => Ok(length),
            (Ok(_), Err(source)) => Err(Fault::Write(source)),
        }
    })
}

fn read_ahead(
    image: &mut dyn Read,
    full: &SyncSender<Written>,
    emptied: &Receiver<Vec<u8>>,
    watching: &dyn Watching,
) -> std::result::Result<u64, Fault> {
    let mut length = 0;

    while let Ok(mut bytes) = emptied.recv() {
        if watching.is_stopped() {
            return Err(Fault::Stopped);
        }

        let size = filled(image, &mut bytes).map_err(Fault::Read)?;

        if size == 0 {
            break;
        }

        length += size as u64;

        if full.send(Written { size, bytes }).is_err() {
            break;
        }
    }

    Ok(length)
}

fn put_down(
    full: &Receiver<Written>,
    empty: &std::sync::mpsc::Sender<Vec<u8>>,
    target: &File,
) -> io::Result<()> {
    const SETTLES_EVERY: u64 = 32 << 20;

    let (mut at, mut settled) = (0, 0);

    while let Ok(Written { size, bytes }) = full.recv() {
        target.write_all_at(&bytes[..size], at)?;
        at += size as u64;

        if at - settled >= SETTLES_EVERY {
            fdatasync(target)?;
            settled = at;
        }

        let _ = empty.send(bytes);
    }

    target.sync_all()
}

fn filled(source: &mut dyn Read, into: &mut [u8]) -> io::Result<usize> {
    let mut size = 0;

    while size < into.len() {
        match source.read(&mut into[size..]) {
            Ok(0) => break,
            Ok(read) => size += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }

    Ok(size)
}
