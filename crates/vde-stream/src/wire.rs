use std::{
    collections::VecDeque,
    env,
    io::{self, IoSlice, IoSliceMut},
    mem::MaybeUninit,
    os::{
        fd::{AsFd, BorrowedFd, OwnedFd},
        unix::net::UnixStream,
    },
    path::PathBuf,
};

use rustix::{
    io::Errno,
    net::{
        RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer,
        SendAncillaryMessage, SendFlags, recvmsg, sendmsg,
    },
};

use crate::{
    error::{Error, Result},
    pod::Pod,
};

const HEAD: usize = 16;
const MOST_FDS: usize = 28;

#[derive(Debug)]
pub struct Heard {
    pub by: u32,
    pub what: u8,
    pub said: Pod,
    pub fds: Vec<Option<OwnedFd>>,
}

#[derive(Debug)]
pub struct Connection {
    socket: UnixStream,
    numbered: u32,
    heard: Vec<u8>,
    fds: VecDeque<OwnedFd>,
}

impl AsFd for Connection {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.socket.as_fd()
    }
}

impl Connection {
    pub fn reached() -> Result<Self> {
        const NAME: &str = "pipewire-0";

        let named = PathBuf::from(env::var_os("PIPEWIRE_REMOTE").unwrap_or_else(|| NAME.into()));
        let at = if named.is_absolute() {
            named
        } else {
            let folder = ["PIPEWIRE_RUNTIME_DIR", "XDG_RUNTIME_DIR"]
                .into_iter()
                .find_map(env::var_os)
                .ok_or(Error::NoFolder)?;

            PathBuf::from(folder).join(named)
        };

        match UnixStream::connect(&at) {
            Ok(socket) => Ok(Self::over(socket)),
            Err(source) => Err(Error::NotReached { at, source }),
        }
    }

    pub const fn over(socket: UnixStream) -> Self {
        Self {
            socket,
            numbered: 0,
            heard: Vec::new(),
            fds: VecDeque::new(),
        }
    }

    pub fn say(&mut self, to: u32, what: u8, said: Vec<Pod>, fds: &[BorrowedFd<'_>]) -> Result<()> {
        let mut body = Vec::new();

        Pod::Struct(said).write(&mut body);

        let head = [
            to,
            u32::from(what) << 24 | body.len() as u32,
            self.numbered,
            fds.len() as u32,
        ];
        let message: Vec<u8> = head
            .into_iter()
            .flat_map(u32::to_ne_bytes)
            .chain(body)
            .collect();

        self.numbered = self.numbered.wrapping_add(1) & 0x3fff_ffff;
        self.send(&message, fds)
    }

    fn send(&self, message: &[u8], fds: &[BorrowedFd<'_>]) -> Result<()> {
        let mut left = message;
        let mut fds = fds.chunks(MOST_FDS);
        let lost = |source| Error::Lost { source };

        while !left.is_empty() {
            let mut room = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MOST_FDS))];

            let mut beside = SendAncillaryBuffer::new(&mut room);

            if let Some(fds) = fds.next() {
                beside.push(SendAncillaryMessage::ScmRights(fds));
            }

            let sent = sendmsg(
                &self.socket,
                &[IoSlice::new(left)],
                &mut beside,
                SendFlags::NOSIGNAL,
            );

            match sent {
                Ok(length) => left = &left[length..],
                Err(Errno::INTR) => {}
                Err(errno) => return Err(lost(io::Error::from(errno))),
            }
        }

        Ok(())
    }

    pub fn hear(&mut self) -> Result<Vec<Heard>> {
        const AT_ONCE: usize = 32 * 1024;

        let mut room = vec![0; AT_ONCE];

        loop {
            let mut beside = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MOST_FDS))];

            let mut beside = RecvAncillaryBuffer::new(&mut beside);

            let taken = recvmsg(
                &self.socket,
                &mut [IoSliceMut::new(&mut room)],
                &mut beside,
                RecvFlags::DONTWAIT | RecvFlags::CMSG_CLOEXEC,
            );
            let length = match taken {
                Ok(taken) if taken.bytes == 0 => return Err(Error::HungUp),
                Ok(taken) => taken.bytes,
                Err(Errno::AGAIN) => return self.understood(),
                Err(Errno::INTR) => continue,

                Err(errno) => {
                    return Err(Error::Lost {
                        source: errno.into(),
                    });
                }
            };

            self.heard.extend(&room[..length]);

            for message in beside.drain() {
                if let RecvAncillaryMessage::ScmRights(fds) = message {
                    self.fds.extend(fds);
                }
            }
        }
    }

    fn understood(&mut self) -> Result<Vec<Heard>> {
        let mut all = Vec::new();
        let mut from = 0;

        while let Some(head) = self.heard[from..].first_chunk::<HEAD>() {
            let words: Vec<u32> = head
                .as_chunks()
                .0
                .iter()
                .map(|word| u32::from_ne_bytes(*word))
                .collect();
            let (length, fds) = ((words[1] & 0xff_ffff) as usize, words[3] as usize);

            let Some(body) = self.heard[from + HEAD..].get(..length) else {
                break;
            };

            if fds > self.fds.len() {
                return Err(Error::NotUnderstood);
            }

            all.push(Heard {
                by: words[0],
                what: (words[1] >> 24) as u8,
                said: Pod::read(body).ok_or(Error::NotUnderstood)?,
                fds: self.fds.drain(..fds).map(Some).collect(),
            });
            from += HEAD + length;
        }

        self.heard.drain(..from);
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs::File,
        io::{Read, Seek, Write},
        os::{fd::AsFd, unix::net::UnixStream},
    };

    use rustix::fs::{MemfdFlags, memfd_create};

    use super::Connection;
    use crate::{error::Error, pod::Pod};

    #[test]
    fn messages_arrive_whole_in_order_and_with_what_was_sent_beside_them() {
        let (ours, theirs) = UnixStream::pair().unwrap();

        let (mut ours, mut theirs) = (Connection::over(ours), Connection::over(theirs));
        let mut memory = File::from(memfd_create("test", MemfdFlags::CLOEXEC).unwrap());

        memory.write_all(b"lent").unwrap();
        ours.say(0, 1, vec![Pod::Int(4)], &[]).unwrap();
        ours.say(2, 6, vec![Pod::Fd(0)], &[memory.as_fd()]).unwrap();

        let mut heard = theirs.hear().unwrap();

        assert_eq!(heard.len(), 2);
        assert_eq!((heard[0].by, heard[0].what), (0, 1));
        assert_eq!((heard[1].by, heard[1].what), (2, 6));
        assert_eq!(heard[0].said, Pod::Struct(vec![Pod::Int(4)]));

        let mut lent = File::from(heard[1].fds[0].take().unwrap());
        let mut text = String::new();

        lent.rewind().unwrap();
        lent.read_to_string(&mut text).unwrap();

        assert_eq!(text, "lent");
        assert!(theirs.hear().unwrap().is_empty());

        drop(ours);

        assert!(matches!(theirs.hear(), Err(Error::HungUp)));
    }

    #[test]
    fn half_a_message_waits_for_its_other_half() {
        let (mut ours, theirs) = UnixStream::pair().unwrap();
        let mut theirs = Connection::over(theirs);
        let mut body = Vec::new();

        Pod::Struct(vec![Pod::Int(9)]).write(&mut body);

        let head = [3, 2 << 24 | body.len() as u32, 0, 0];
        let message: Vec<u8> = head
            .into_iter()
            .flat_map(u32::to_ne_bytes)
            .chain(body)
            .collect();

        ours.write_all(&message[..20]).unwrap();

        assert!(theirs.hear().unwrap().is_empty());

        ours.write_all(&message[20..]).unwrap();

        assert_eq!(
            theirs.hear().unwrap()[0].said,
            Pod::Struct(vec![Pod::Int(9)])
        );
    }
}
