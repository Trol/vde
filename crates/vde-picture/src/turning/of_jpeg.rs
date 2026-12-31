use std::{
    io::Cursor,
    ops::{ControlFlow, Range},
};

use crate::{
    shot::{EXIF, Tiff, is_a_frame, walk_a_jpeg},
    turn::{Side, Turn},
    turning::exif,
};

const MPF: &[u8] = b"MPF\0";
const MOST_IN_A_SEGMENT: usize = u16::MAX as usize - 2;

#[derive(Debug, Default)]
struct Segments {
    has_a_frame: bool,
    leading_end: usize,
    exif: Option<Range<usize>>,
    mpf: Option<Range<usize>>,
}

pub(super) fn turned(bytes: &[u8], side: Side) -> Option<Vec<u8>> {
    let segments = segments_of(bytes);

    segments.has_a_frame.then_some(())?;

    let (replaced, tiff) = match &segments.exif {
        Some(body) => {
            let old = &bytes[body.start + EXIF.len()..body.end];

            (body.start - 4..body.end, exif::turned(old, side)?)
        }

        None => (
            segments.leading_end..segments.leading_end,
            exif::minimal(Turn::default().then(side)),
        ),
    };
    let length = EXIF.len() + tiff.len();

    (length <= MOST_IN_A_SEGMENT).then_some(())?;

    let segment = [
        &[0xff, 0xe1],
        &(length as u16 + 2).to_be_bytes()[..],
        EXIF,
        &tiff,
    ]
    .concat();
    let grown = segment.len().checked_sub(replaced.len())?;
    let mut turned = [&bytes[..replaced.start], &segment, &bytes[replaced.end..]].concat();

    if grown > 0
        && let Some(mpf) = segments.mpf
    {
        let is_before = mpf.start < replaced.start;
        let start = if is_before {
            mpf.start
        } else {
            mpf.start + grown
        };
        let index = turned.get_mut(start + MPF.len()..start + mpf.len())?;

        move_the_pictures(index, u32::try_from(grown).ok()?, is_before);
    }

    Some(turned)
}

fn segments_of(bytes: &[u8]) -> Segments {
    const JFIF_HOLDER: u8 = 0xe0;
    const EXIF_HOLDER: u8 = 0xe1;
    const MPF_HOLDER: u8 = 0xe2;

    let mut segments = Segments {
        leading_end: 2,
        ..Segments::default()
    };

    walk_a_jpeg(&mut Cursor::new(bytes), |_, kind, at, length| {
        let body = at as usize..at as usize + length as usize;
        let Some(held) = bytes.get(body.clone()) else {
            return ControlFlow::Break(());
        };

        if kind == JFIF_HOLDER && body.start == segments.leading_end + 4 {
            segments.leading_end = body.end;
        }

        if kind == EXIF_HOLDER && segments.exif.is_none() && held.starts_with(EXIF) {
            segments.exif = Some(body.clone());
        }

        if kind == MPF_HOLDER && segments.mpf.is_none() && held.starts_with(MPF) {
            segments.mpf = Some(body);
        }

        segments.has_a_frame |= is_a_frame(kind);
        ControlFlow::Continue(())
    });

    segments
}

fn move_the_pictures(index: &mut [u8], grown: u32, is_before: bool) {
    const ENTRIES: u16 = 0xb002;
    const EACH: usize = 16;
    const MOST_ENTRIES: usize = 64;

    let Some((read, first)) = Tiff::of(index) else {
        return;
    };

    let Some(tag) = read
        .tags(first)
        .into_iter()
        .find(|tag| tag.number == ENTRIES)
    else {
        return;
    };
    let Some(start) = read.value_at(&tag) else {
        return;
    };

    let changes: Vec<(usize, [u8; 4])> = (0..(tag.count as usize / EACH).min(MOST_ENTRIES))
        .filter_map(|place| {
            let at = start.checked_add(place * EACH)?;
            let size_at = at.checked_add(4)?;
            let offset_at = at.checked_add(8)?;
            let offset = read.long(offset_at)?;

            if offset == 0 {
                let size = read.long(size_at)?;

                Some((size_at, read.long_bytes(size.saturating_add(grown))))
            } else {
                is_before.then(|| (offset_at, read.long_bytes(offset.saturating_add(grown))))
            }
        })
        .collect();

    for (at, value) in changes {
        if let Some(into) = index.get_mut(at..at + 4) {
            into.copy_from_slice(&value);
        }
    }
}
