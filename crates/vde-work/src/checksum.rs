use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

use md5::Md5;
use rustix::fs::{Advice, OFlags, fadvise};
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};

use crate::{
    copying::Going,
    error::{Error, Result},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    Crc32,
    Md5,
    Sha1,
    Sha256,
    Sha512,
    Blake3,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checksum {
    pub algorithm: Algorithm,
    pub said: String,
}

struct Chunk {
    held: Vec<u8>,
    filled: usize,
}

enum Unread {
    Stopped,
    Failed(io::Error),
}

trait Summing: Send {
    fn take(&mut self, bytes: &[u8]);
    fn said(self: Box<Self>) -> String;
}

struct Digested<D>(D);

impl Algorithm {
    pub const ALL: [Self; 6] = [
        Self::Crc32,
        Self::Md5,
        Self::Sha1,
        Self::Sha256,
        Self::Sha512,
        Self::Blake3,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Crc32 => "CRC32",
            Self::Md5 => "MD5",
            Self::Sha1 => "SHA-1",
            Self::Sha256 => "SHA-256",
            Self::Sha512 => "SHA-512",
            Self::Blake3 => "BLAKE3",
        }
    }

    fn summing(self) -> Box<dyn Summing> {
        match self {
            Self::Crc32 => Box::new(crc32fast::Hasher::new()),
            Self::Md5 => Box::new(Digested(Md5::new())),
            Self::Sha1 => Box::new(Digested(Sha1::new())),
            Self::Sha256 => Box::new(Digested(Sha256::new())),
            Self::Sha512 => Box::new(Digested(Sha512::new())),
            Self::Blake3 => Box::new(blake3::Hasher::new()),
        }
    }
}

impl<D: Digest + Send> Summing for Digested<D> {
    fn take(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    fn said(self: Box<Self>) -> String {
        in_digits(&self.0.finalize())
    }
}

impl Summing for crc32fast::Hasher {
    fn take(&mut self, bytes: &[u8]) {
        self.update(bytes);
    }

    fn said(self: Box<Self>) -> String {
        format!("{:08x}", self.finalize())
    }
}

impl Summing for blake3::Hasher {
    fn take(&mut self, bytes: &[u8]) {
        self.update(bytes);
    }

    fn said(self: Box<Self>) -> String {
        in_digits(self.finalize().as_bytes())
    }
}

pub fn checksums_of(path: &Path, going: &Going) -> Result<Vec<Checksum>> {
    const AT_ONCE: usize = 1 << 20;
    const HELD: usize = 8;

    let failed = |source| Error::read(path, source);
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NONBLOCK.bits().cast_signed())
        .open(path)
        .map_err(failed)?;
    let about = file.metadata().map_err(failed)?;

    if !about.is_file() {
        return Err(Error::NotAFile {
            path: path.to_path_buf(),
        });
    }

    let _ = fadvise(&file, 0, None, Advice::Sequential);

    going.expect(about.len());

    let (gives_back, given_back) = channel();
    let length = usize::try_from(about.len())
        .unwrap_or(AT_ONCE)
        .clamp(1, AT_ONCE);

    for _ in 0..HELD {
        let _ = gives_back.send(vec![0; length]);
    }

    thread::scope(|scope| {
        let (chunks, sums): (Vec<_>, Vec<_>) = Algorithm::ALL
            .into_iter()
            .map(|algorithm| {
                let (chunks, taken) = channel();
                let gives_back = gives_back.clone();
                let sum = scope.spawn(move || Checksum {
                    algorithm,
                    said: summed(algorithm, &taken, &gives_back),
                });

                (chunks, sum)
            })
            .unzip();

        read_out(&mut file, &chunks, (&gives_back, &given_back), going).map_err(
            |error| match error {
                Unread::Stopped => Error::Stopped,
                Unread::Failed(source) => failed(source),
            },
        )?;
        drop(chunks);

        Ok(sums.into_iter().filter_map(|sum| sum.join().ok()).collect())
    })
}

fn read_out(
    file: &mut File,
    chunks: &[Sender<Arc<Chunk>>],
    (gives_back, given_back): (&Sender<Vec<u8>>, &Receiver<Vec<u8>>),
    going: &Going,
) -> std::result::Result<(), Unread> {
    while let Ok(mut held) = given_back.recv() {
        if going.is_stopped() {
            return Err(Unread::Stopped);
        }

        let filled = file.read(&mut held).map_err(Unread::Failed)?;

        if filled == 0 {
            break;
        }

        let chunk = Arc::new(Chunk { held, filled });

        for taken in chunks {
            let _ = taken.send(Arc::clone(&chunk));
        }

        give_back(chunk, gives_back);
        going.advance(filled as u64);
    }

    Ok(())
}

fn summed(
    algorithm: Algorithm,
    taken: &Receiver<Arc<Chunk>>,
    gives_back: &Sender<Vec<u8>>,
) -> String {
    let mut sum = algorithm.summing();

    for chunk in taken {
        sum.take(&chunk.held[..chunk.filled]);
        give_back(chunk, gives_back);
    }

    sum.said()
}

fn give_back(chunk: Arc<Chunk>, gives_back: &Sender<Vec<u8>>) {
    if let Some(chunk) = Arc::into_inner(chunk) {
        let _ = gives_back.send(chunk.held);
    }
}

fn in_digits(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";

    bytes
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 0xf])
        .map(|digit| char::from(DIGITS[usize::from(digit)]))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::{fs, sync::Arc, time::Instant};

    use rustix::fs::{CWD, FileType, Mode, mknodat};
    use sha2::{Digest, Sha256};

    use super::{Algorithm, checksums_of, in_digits};
    use crate::{copying::Going, error::Error, scratch::Scratch};

    fn quiet() -> Going {
        Going::new(|_| {})
    }

    #[test]
    fn a_file_has_a_checksum_of_every_kind() {
        let scratch = Scratch::new("checksums");

        fs::write(scratch.at("abc"), "abc").unwrap();

        let sums = checksums_of(&scratch.at("abc"), &quiet()).unwrap();
        let said: Vec<(Algorithm, &str)> = sums
            .iter()
            .map(|sum| (sum.algorithm, sum.said.as_str()))
            .collect();

        assert_eq!(
            said,
            [
                (Algorithm::Crc32, "352441c2"),
                (Algorithm::Md5, "900150983cd24fb0d6963f7d28e17f72"),
                (Algorithm::Sha1, "a9993e364706816aba3e25717850c26c9cd0d89d"),
                (
                    Algorithm::Sha256,
                    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
                ),
                (
                    Algorithm::Sha512,
                    "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a\
                     2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
                ),
                (
                    Algorithm::Blake3,
                    "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85"
                ),
            ]
        );
    }

    #[test]
    fn a_file_of_many_parts_is_read_whole_and_in_order() {
        let scratch = Scratch::new("checksums-long");
        let bytes: Vec<u8> = (0..11_000_003_u32).map(|at| (at % 251) as u8).collect();
        let going = Arc::new(quiet());

        fs::write(scratch.at("long"), &bytes).unwrap();

        let sums = checksums_of(&scratch.at("long"), &going).unwrap();
        let sha256 = sums
            .iter()
            .find(|sum| sum.algorithm == Algorithm::Sha256)
            .unwrap();

        assert_eq!(sums.len(), Algorithm::ALL.len());
        assert_eq!(sha256.said, in_digits(&Sha256::digest(&bytes)));
        assert_eq!((going.done(), going.whole()), (11_000_003, 11_000_003));
    }

    #[test]
    fn a_pipe_is_not_waited_for_a_stop_is_heard_and_an_empty_file_has_checksums_too() {
        let scratch = Scratch::new("checksums-pipe");
        let (pipe, file) = (scratch.at("pipe"), scratch.at("file"));

        mknodat(CWD, &pipe, FileType::Fifo, Mode::RUSR | Mode::WUSR, 0).unwrap();
        fs::write(&file, "").unwrap();

        let going = quiet();

        assert!(matches!(
            checksums_of(&pipe, &going),
            Err(Error::NotAFile { .. })
        ));
        assert_eq!(
            checksums_of(&file, &going).unwrap()[1].said,
            "d41d8cd98f00b204e9800998ecf8427e"
        );

        going.stop();

        assert!(matches!(checksums_of(&file, &going), Err(Error::Stopped)));
    }

    #[test]
    #[ignore = "measures"]
    fn how_long_a_gigabyte_takes() {
        let scratch = Scratch::new("checksums-speed");

        fs::write(scratch.at("large"), vec![7; 1 << 30]).unwrap();

        let started = Instant::now();

        checksums_of(&scratch.at("large"), &quiet()).unwrap();
        println!("{:?}", started.elapsed());
    }
}
