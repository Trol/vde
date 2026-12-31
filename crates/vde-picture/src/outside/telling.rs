use std::{
    fs::File,
    io::{self, Seek, Write},
    os::{fd::AsFd, unix::net::UnixStream},
    path::Path,
    time::Instant,
};

use vde_core::Rect;

use crate::{
    cutting::{Coding, cut_bytes},
    error::{Error, Result},
    outside::{
        Call, Done, OUTSIDE, Order, Outside, Purpose, Said, Shape, hand_over, hears, hears_said,
    },
    read::{MOST_BYTES, opened},
    shot::{MOST_LETTERS, Shot, Taken, shot_in},
    turn::{Side, Turn},
    turning::turned_bytes,
};

const MOST_TOLD: u64 = 4096;
const MOST_WRITTEN: u64 = 2 * MOST_BYTES;

impl Outside {
    pub(super) fn told(&self, path: &Path) -> Result<Shot> {
        self.made_by(Purpose::Showing, path, &Call::default(), |talk, until| {
            let (file, length) = opened(path)?;
            let order = Order {
                shape: Shape::Told,
                side: 0,
                length,
            };

            Ok(asked_to_tell(talk, order, &file, until))
        })
    }

    pub(super) fn written_anew(
        &self,
        path: &Path,
        shape: Shape,
        given: impl Fn() -> Result<(File, u64)>,
    ) -> Result<Vec<u8>> {
        let (done, bytes) =
            self.made_by(Purpose::Showing, path, &Call::default(), |talk, until| {
                let (file, length) = given()?;
                let order = Order {
                    shape,
                    side: 0,
                    length,
                };

                Ok(asked_to_write(talk, order, &file, until))
            })?;
        let path = path.to_path_buf();

        match done {
            Done::Made => Ok(bytes),
            Done::CannotBeTurned => Err(Error::CannotBeTurned { path }),
            Done::CannotBeCut => Err(Error::CannotBeCut { path }),
            Done::Failed | Done::Ended => Err(Error::NotRead { path }),
        }
    }
}

pub(crate) fn told(path: &Path) -> Result<Shot> {
    match OUTSIDE.get() {
        Some(outside) => outside.told(path),

        None => {
            let (mut file, _) = opened(path)?;

            Ok(shot_in(&mut file))
        }
    }
}

pub(crate) fn cut(path: &Path, part: Rect, coding: Coding) -> Result<Vec<u8>> {
    let shape = Shape::Cropped { part, coding };

    match OUTSIDE.get() {
        Some(outside) => outside.written_anew(path, shape, || opened(path)),

        None => {
            let (file, length) = opened(path)?;

            cut_bytes(file, path, length, part, coding)
        }
    }
}

pub(crate) fn turned(path: &Path, file: File, length: u64, side: Side) -> Result<Vec<u8>> {
    match OUTSIDE.get() {
        Some(outside) => outside.written_anew(path, Shape::Turned(side), || {
            let failed = |source| Error::Read {
                path: path.to_path_buf(),
                source,
            };
            let mut file = file.try_clone().map_err(failed)?;

            file.rewind().map_err(failed)?;
            Ok((file, length))
        }),

        None => turned_bytes(file, path, length, side),
    }
}

pub(super) fn tells(talk: &mut File, mut picture: File) -> io::Result<()> {
    let written = written(&shot_in(&mut picture));
    let said = Said {
        length: written.len() as u64,
        ..Said::of(Done::Made)
    };

    talk.write_all(&said.written())?;
    talk.write_all(&written)
}

pub(super) fn cuts(
    talk: &mut File,
    picture: File,
    length: u64,
    part: Rect,
    coding: Coding,
) -> io::Result<()> {
    answers(
        talk,
        cut_bytes(picture, Path::new(""), length, part, coding),
    )
}

pub(super) fn turns(talk: &mut File, picture: File, length: u64, side: Side) -> io::Result<()> {
    answers(talk, turned_bytes(picture, Path::new(""), length, side))
}

fn answers(talk: &mut File, bytes: Result<Vec<u8>>) -> io::Result<()> {
    let (done, bytes) = match bytes {
        Ok(bytes) => (Done::Made, bytes),
        Err(Error::CannotBeTurned { .. }) => (Done::CannotBeTurned, Vec::new()),
        Err(Error::CannotBeCut { .. }) => (Done::CannotBeCut, Vec::new()),
        Err(_) => (Done::Failed, Vec::new()),
    };

    let said = Said {
        length: bytes.len() as u64,
        ..Said::of(done)
    };

    talk.write_all(&said.written())?;
    talk.write_all(&bytes)
}

fn asked_to_write(
    talk: &UnixStream,
    order: Order,
    file: &File,
    until: Instant,
) -> io::Result<(Done, Vec<u8>)> {
    hand_over(talk, &order.written(), &[file.as_fd()])?;

    let said = hears_said(talk, until)?;

    Ok((said.done, followed_by(talk, said, MOST_WRITTEN, until)?))
}

fn asked_to_tell(talk: &UnixStream, order: Order, file: &File, until: Instant) -> io::Result<Shot> {
    hand_over(talk, &order.written(), &[file.as_fd()])?;

    let said = hears_said(talk, until)?;
    let written = followed_by(talk, said, MOST_TOLD, until)?;

    read_back(&written).ok_or_else(|| io::ErrorKind::InvalidData.into())
}

pub(super) fn followed_by(
    talk: &UnixStream,
    said: Said,
    most: u64,
    until: Instant,
) -> io::Result<Vec<u8>> {
    const AT_ONCE: u64 = 1 << 20;

    if said.length > most {
        return Err(io::ErrorKind::InvalidData.into());
    }

    let mut bytes = Vec::new();
    let mut left = said.length;

    while left > 0 {
        let next = left.min(AT_ONCE);
        let start = bytes.len();

        bytes.resize(start + next as usize, 0);
        hears(talk, &mut bytes[start..], until)?;
        left -= next;
    }

    Ok(bytes)
}

fn written(shot: &Shot) -> Vec<u8> {
    let mut written = Vec::new();

    let mut pair = |pair: Option<(u32, u32)>| {
        written.push(u8::from(pair.is_some()));

        let (first, second) = pair.unwrap_or_default();

        written.extend(first.to_ne_bytes());
        written.extend(second.to_ne_bytes());
    };

    pair(shot.size);
    pair(shot.exposure);
    pair(shot.f_number);
    pair(shot.iso.map(|iso| (iso, 0)));

    for text in [&shot.make, &shot.model, &shot.lens] {
        let text = text.as_deref().unwrap_or_default();
        let length = u16::try_from(text.len()).unwrap_or_default();

        written.extend(length.to_ne_bytes());
        written.extend(&text.as_bytes()[..usize::from(length)]);
    }

    let taken = shot.taken.unwrap_or(Taken {
        year: 0,
        month: 0,
        day: 0,
        hour: 0,
        minute: 0,
    });

    written.extend(taken.year.to_ne_bytes());
    written.extend([taken.month, taken.day, taken.hour, taken.minute]);
    written.extend(shot.turn.orientation().to_ne_bytes());
    written
}

fn read_back(written: &[u8]) -> Option<Shot> {
    let mut rest = written;

    let pair = |rest: &mut &[u8]| -> Option<Option<(u32, u32)>> {
        let [is_there] = taken_from(rest)?;
        let first = u32::from_ne_bytes(taken_from(rest)?);
        let second = u32::from_ne_bytes(taken_from(rest)?);

        Some((is_there != 0).then_some((first, second)))
    };
    let text = |rest: &mut &[u8]| -> Option<Option<String>> {
        let length = usize::from(u16::from_ne_bytes(taken_from(rest)?));

        if length > 3 * MOST_LETTERS {
            return None;
        }

        let (text, after) = rest.split_at_checked(length)?;
        let text = std::str::from_utf8(text).ok()?;

        *rest = after;

        (!text.chars().any(char::is_control)).then(|| (!text.is_empty()).then(|| text.to_owned()))
    };

    let mut shot = Shot {
        size: pair(&mut rest)?,
        exposure: pair(&mut rest)?,
        f_number: pair(&mut rest)?,
        iso: pair(&mut rest)?.map(|(iso, _)| iso),
        make: text(&mut rest)?,
        model: text(&mut rest)?,
        lens: text(&mut rest)?,
        ..Shot::default()
    };

    let year = u16::from_ne_bytes(taken_from(&mut rest)?);
    let [month, day, hour, minute] = taken_from(&mut rest)?;
    let orientation = u16::from_ne_bytes(taken_from(&mut rest)?);

    let is_a_time =
        (1..=12).contains(&month) && (1..=31).contains(&day) && hour < 24 && minute < 60;

    shot.taken = (year > 0).then_some(Taken {
        year,
        month,
        day,
        hour,
        minute,
    });

    if (year > 0 && !is_a_time) || !(1..=8).contains(&orientation) || !rest.is_empty() {
        return None;
    }

    shot.turn = Turn::of(u32::from(orientation));
    Some(shot)
}

fn taken_from<const N: usize>(rest: &mut &[u8]) -> Option<[u8; N]> {
    let (taken, after) = rest.split_first_chunk()?;

    *rest = after;
    Some(*taken)
}

#[cfg(test)]
mod tests {
    use super::{Shot, Taken, Turn, read_back, written};

    #[test]
    fn what_a_camera_wrote_is_read_back_as_it_was_told_and_nothing_odd_is_believed() {
        let shot = Shot {
            size: Some((6000, 4000)),
            make: Some("Maker".to_owned()),
            lens: Some("35 mm ƒ/2".to_owned()),
            exposure: Some((1, 250)),
            iso: Some(100),
            taken: Some(Taken {
                year: 2026,
                month: 12,
                day: 31,
                hour: 23,
                minute: 59,
            }),
            turn: Turn::of(6),
            ..Shot::default()
        };

        let told = written(&shot);
        let mut long = told.clone();

        long.push(0);

        assert_eq!(read_back(&told), Some(shot));
        assert_eq!(read_back(&written(&Shot::default())), Some(Shot::default()));
        assert_eq!(read_back(&told[..told.len() - 1]), None);
        assert_eq!(read_back(&long), None);
        assert_eq!(read_back(&[0xff; 64]), None);
    }
}
