use std::{
    io::{Cursor, Read, Seek},
    ops::ControlFlow,
    path::Path,
};

use vde_core::{Pixels, Size};

use crate::{
    error::{Error, Result},
    read::{decoded, jpeg_size, of_a_jpeg, opened, whole},
    shot::{EXIF, Shot, Tiff, exactly, frame_size, is_a_frame, shot_in, walk_a_jpeg, whole_part},
    turn::Turn,
};

const MOST_STORED: u64 = 2 << 20;

#[derive(Debug, Default)]
struct Head {
    size: Option<Size>,
    turn: Turn,
    thumbnail: Option<Vec<u8>>,
    larger: Vec<Stored>,
}

#[derive(Clone, Copy, Debug)]
struct Stored {
    at: u64,
    length: u64,
}

pub fn preview(path: &Path, side: u32, is_far_away: bool) -> Result<Pixels> {
    const MOST_BYTES: u64 = 64 << 20;
    const MOST_BYTES_FAR_AWAY: u64 = 4 << 20;

    let (mut file, size) = opened(path)?;
    let mut most = MOST_BYTES;

    if is_far_away {
        if let Some(small) = embedded(&mut file, side) {
            return Ok(small);
        }

        file.rewind().map_err(|source| Error::Read {
            path: path.to_path_buf(),
            source,
        })?;
        most = MOST_BYTES_FAR_AWAY;
    }

    let bytes = whole(file, path, size, most)?;
    let turn = shot_in(&mut Cursor::new(&bytes)).turn;

    Ok(turn.applied(shrunk(decoded(&bytes, side)?, side)))
}

fn embedded(from: &mut (impl Read + Seek), side: u32) -> Option<Pixels> {
    let mut head = head_of(from)?;

    let size = head.size?;

    head.larger.sort_by_key(|stored| stored.length);

    let small = head
        .thumbnail
        .and_then(|bytes| fitting(&bytes, size, side))
        .or_else(|| {
            head.larger.iter().find_map(|stored| {
                let bytes = whole_part(from, stored.at, stored.length)?;

                fitting(&bytes, size, side)
            })
        })?;

    Some(head.turn.applied(shrunk(small, side)))
}

fn head_of(from: &mut (impl Read + Seek)) -> Option<Head> {
    const EXIF_HOLDER: u8 = 0xe1;
    const MPF_HOLDER: u8 = 0xe2;
    const MPF: [u8; 4] = *b"MPF\0";
    const MOST_HEAD: u64 = 1 << 20;

    (exactly::<3>(from, 0)? == [0xff, 0xd8, 0xff]).then_some(())?;

    let mut head = Head::default();
    let mut has_exif = false;

    walk_a_jpeg(from, |from, kind, at, length| {
        if at > MOST_HEAD {
            return ControlFlow::Break(());
        }

        if is_a_frame(kind) {
            head.size = frame_size(from, at)
                .filter(|(width, height)| *width > 0 && *height > 0)
                .map(|(width, height)| Size {
                    width: width.cast_signed(),
                    height: height.cast_signed(),
                });
            return ControlFlow::Break(());
        }

        if kind == EXIF_HOLDER
            && !has_exif
            && let Some(bytes) = whole_part(from, at, length)
            && let Some(exif) = bytes.strip_prefix(EXIF)
        {
            let mut shot = Shot::default();

            shot.read_exif(exif);
            has_exif = true;
            head.turn = shot.turn;
            head.thumbnail = thumbnail_in(exif);
        }

        if kind == MPF_HOLDER
            && exactly::<4>(from, at) == Some(MPF)
            && let Some(bytes) = whole_part(from, at, length)
        {
            head.larger = larger_in(&bytes[MPF.len()..], at + MPF.len() as u64);
        }

        ControlFlow::Continue(())
    });

    Some(head)
}

fn thumbnail_in(exif: &[u8]) -> Option<Vec<u8>> {
    const BEGINS: u16 = 0x0201;
    const LENGTH: u16 = 0x0202;

    let (tiff, first) = Tiff::of(exif)?;

    let tags = tiff.tags(tiff.after(first)?);
    let number = |number| {
        let tag = tags.iter().find(|tag| tag.number == number)?;

        Some(tiff.whole(tag)? as usize)
    };
    let (at, length) = (number(BEGINS)?, number(LENGTH)?);

    Some(exif.get(at..at.checked_add(length)?)?.to_vec())
}

fn larger_in(mpf: &[u8], begins_at: u64) -> Vec<Stored> {
    const ENTRIES: u16 = 0xb002;
    const EACH: usize = 16;
    const MOST_ENTRIES: usize = 16;
    const KIND: u32 = 0x00ff_ffff;
    const SHOWN_SMALL: [u32; 2] = [0x0001_0001, 0x0001_0002];

    let Some((tiff, first)) = Tiff::of(mpf) else {
        return Vec::new();
    };
    let Some(tag) = tiff
        .tags(first)
        .into_iter()
        .find(|tag| tag.number == ENTRIES)
    else {
        return Vec::new();
    };
    let Some(start) = tiff.value_at(&tag) else {
        return Vec::new();
    };

    (0..(tag.count as usize / EACH).min(MOST_ENTRIES))
        .filter_map(|place| {
            let at = start.checked_add(place * EACH)?;
            let (kind, length, offset) = (
                tiff.long(at)? & KIND,
                u64::from(tiff.long(at.checked_add(4)?)?),
                u64::from(tiff.long(at.checked_add(8)?)?),
            );
            let is_wanted = SHOWN_SMALL.contains(&kind) && offset > 0 && length <= MOST_STORED;

            is_wanted.then_some(Stored {
                at: begins_at + offset,
                length,
            })
        })
        .collect()
}

fn fitting(bytes: &[u8], of: Size, side: u32) -> Option<Pixels> {
    const MOST_ACROSS: i32 = 4096;

    let small = jpeg_size(bytes)?;

    let longest = |size: Size| size.width.max(size.height);
    let needed = longest(of).min(i32::try_from(side).unwrap_or(i32::MAX));
    let is_large_enough = (needed..=MOST_ACROSS).contains(&longest(small));

    let off = i64::from(small.height) * i64::from(of.width)
        - i64::from(small.width) * i64::from(of.height);
    let is_of_the_same_shape = off.abs() <= i64::from(longest(of));

    (is_large_enough && is_of_the_same_shape).then_some(())?;
    of_a_jpeg(bytes).ok()
}

fn shrunk(pixels: Pixels, side: u32) -> Pixels {
    let Size { width, height } = pixels.size;

    let longest = i64::from(width.max(height).max(1));
    let side = i64::from(side);

    if longest <= side {
        return pixels;
    }

    let fitting = |length: i32| ((i64::from(length) * side / longest) as i32).max(1);
    let to = Size {
        width: fitting(width),
        height: fitting(height),
    };

    vde_core::scaled(&pixels, to)
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        io::{self, Cursor, Read, Seek, SeekFrom},
        path::PathBuf,
        process,
    };

    use vde_core::Pixels;

    use super::{embedded, preview};
    use crate::Error;

    const BRIGHT: u8 = 228;
    const GREY: u8 = 128;
    const NOT_TURNED: u16 = 1;
    const TURNED_RIGHT: u16 = 6;

    struct Furthest<R> {
        inner: R,
        read_to: u64,
    }

    impl<R: Read + Seek> Read for Furthest<R> {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            let read = self.inner.read(into)?;

            self.read_to = self.read_to.max(self.inner.stream_position()?);
            Ok(read)
        }
    }

    impl<R: Seek> Seek for Furthest<R> {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            self.inner.seek(to)
        }
    }

    fn segment(kind: u8, body: &[u8]) -> Vec<u8> {
        let length = (body.len() as u16 + 2).to_be_bytes();

        [&[0xff, kind], &length[..], body].concat()
    }

    fn data_of(blocks: usize) -> Vec<u8> {
        let mut bits = Vec::new();
        let mut put = |value: u32, length: u32| {
            bits.extend((0..length).rev().map(|place| value >> place & 1 == 1));
        };

        for block in 0..blocks {
            match block {
                0 => {
                    put(0b10, 2);
                    put(800, 10);
                }

                1 => {
                    put(0b10, 2);
                    put(1023 - 800, 10);
                }

                _ => put(0, 1),
            }

            put(0, 1);
        }

        while bits.len() % 8 != 0 {
            bits.push(true);
        }

        bits.chunks(8)
            .flat_map(|byte| {
                let byte = byte.iter().fold(0, |byte, bit| byte << 1 | u8::from(*bit));

                if byte == 0xff {
                    vec![0xff, 0]
                } else {
                    vec![byte]
                }
            })
            .collect()
    }

    fn jpeg(width: u16, height: u16, before: &[Vec<u8>]) -> Vec<u8> {
        let [high, low] = height.to_be_bytes();
        let [wide_high, wide_low] = width.to_be_bytes();
        let blocks = usize::from(width.div_ceil(8)) * usize::from(height.div_ceil(8));

        let table = |class: u8, counts: [u8; 2], symbols: &[u8]| {
            segment(0xc4, &[&[class][..], &counts, &[0; 14], symbols].concat())
        };

        [
            vec![0xff, 0xd8],
            before.concat(),
            segment(0xdb, &[&[0][..], &[1; 64]].concat()),
            segment(0xc0, &[8, high, low, wide_high, wide_low, 1, 1, 0x11, 0]),
            table(0x00, [1, 1], &[0, 10]),
            table(0x10, [1, 0], &[0]),
            segment(0xda, &[1, 1, 0, 0, 63, 0]),
            data_of(blocks),
            vec![0xff, 0xd9],
        ]
        .concat()
    }

    fn tag(number: u16, kind: u16, count: u32, value: u32) -> Vec<u8> {
        [
            &number.to_le_bytes()[..],
            &kind.to_le_bytes(),
            &count.to_le_bytes(),
            &value.to_le_bytes(),
        ]
        .concat()
    }

    fn directory(tags: &[Vec<u8>], next: u32) -> Vec<u8> {
        [
            (tags.len() as u16).to_le_bytes().to_vec(),
            tags.concat(),
            next.to_le_bytes().to_vec(),
        ]
        .concat()
    }

    fn tiff_start() -> Vec<u8> {
        [&b"II"[..], &42_u16.to_le_bytes(), &8_u32.to_le_bytes()].concat()
    }

    fn exif(orientation: u16, thumbnail: &[u8]) -> Vec<u8> {
        let second_at = 8 + 2 + 12 + 4;
        let data_at = second_at + 2 + 2 * 12 + 4;

        segment(
            0xe1,
            &[
                b"Exif\0\0".to_vec(),
                tiff_start(),
                directory(&[tag(0x0112, 3, 1, u32::from(orientation))], second_at),
                directory(
                    &[
                        tag(0x0201, 4, 1, data_at),
                        tag(0x0202, 4, 1, thumbnail.len() as u32),
                    ],
                    0,
                ),
                thumbnail.to_vec(),
            ]
            .concat(),
        )
    }

    fn mpf(length: usize, offset: usize) -> Vec<u8> {
        let entry = |kind: u32, length: usize, offset: usize| {
            [
                kind.to_le_bytes(),
                (length as u32).to_le_bytes(),
                (offset as u32).to_le_bytes(),
                [0; 4],
            ]
            .concat()
        };

        segment(
            0xe2,
            &[
                b"MPF\0".to_vec(),
                tiff_start(),
                directory(&[tag(0xb002, 7, 32, 8 + 2 + 12 + 4)], 0),
                entry(0x2003_0000, 0, 0),
                entry(0x0001_0002, length, offset),
            ]
            .concat(),
        )
    }

    fn with_a_stored_preview(main: [u16; 2], thumbnail: [u16; 2], stored: &[u8]) -> Vec<u8> {
        let [width, height] = main;
        let thumbnail = exif(TURNED_RIGHT, &jpeg(thumbnail[0], thumbnail[1], &[]));
        let without = jpeg(width, height, &[thumbnail.clone(), mpf(0, 0)]);
        let index_begins_at = 2 + thumbnail.len() + 8;

        let index = mpf(stored.len(), without.len() - index_begins_at);

        [jpeg(width, height, &[thumbnail, index]), stored.to_vec()].concat()
    }

    fn size_of(pixels: &Pixels) -> (i32, i32) {
        (pixels.size.width, pixels.size.height)
    }

    fn brightness_at(pixels: &Pixels, x: i32, y: i32) -> u8 {
        pixels.bytes[(y * pixels.size.width + x) as usize * 4]
    }

    fn small(bytes: &[u8], side: u32) -> Option<Pixels> {
        embedded(&mut Cursor::new(bytes), side)
    }

    fn written(name: &str, bytes: &[u8]) -> PathBuf {
        let path = env::temp_dir().join(format!("vde-picture-{name}-{}", process::id()));

        fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn the_small_picture_a_camera_wrote_is_taken_and_stood_up_as_the_large_one_says() {
        let bytes = jpeg(640, 480, &[exif(TURNED_RIGHT, &jpeg(160, 120, &[]))]);

        let pixels = small(&bytes, 160).unwrap();

        assert_eq!(size_of(&pixels), (120, 160));
        assert_eq!(brightness_at(&pixels, 119, 0), BRIGHT);
        assert_eq!(brightness_at(&pixels, 0, 0), GREY);
        assert_eq!(size_of(&small(&bytes, 80).unwrap()), (60, 80));
    }

    #[test]
    fn a_small_picture_of_another_shape_or_too_small_for_the_size_shown_is_left() {
        let with = |width, height, small: &[u8]| jpeg(width, height, &[exif(NOT_TURNED, small)]);
        let barred = jpeg(160, 120, &[]);

        assert!(small(&with(600, 400, &barred), 128).is_none());
        assert!(small(&with(480, 640, &barred), 128).is_none());
        assert!(small(&with(600, 400, &jpeg(160, 107, &[])), 128).is_some());
        assert!(small(&with(640, 480, &barred), 192).is_none());
        assert!(small(&with(96, 72, &jpeg(96, 72, &[])), 192).is_some());
        assert!(small(&jpeg(640, 480, &[]), 128).is_none());
    }

    #[test]
    fn a_larger_small_picture_behind_the_large_one_is_found_by_the_head() {
        let bytes = with_a_stored_preview([1200, 900], [160, 120], &jpeg(640, 480, &[]));

        let pixels = small(&bytes, 256).unwrap();

        assert_eq!(size_of(&pixels), (192, 256));
        assert_eq!(size_of(&small(&bytes, 128).unwrap()), (96, 128));
        assert!(small(&bytes, 700).is_none());
    }

    #[test]
    fn no_more_than_the_head_of_a_file_is_read_for_its_small_picture() {
        let mut bytes = jpeg(640, 480, &[exif(NOT_TURNED, &jpeg(160, 120, &[]))]);

        let head = bytes.len() as u64;

        bytes.resize(8 << 20, 0);

        let mut from = Furthest {
            inner: Cursor::new(&bytes),
            read_to: 0,
        };

        assert!(embedded(&mut from, 128).is_some());
        assert!(from.read_to < head, "{} of {head}", from.read_to);
    }

    #[test]
    fn a_large_picture_far_away_is_shown_by_its_small_one_and_near_by_by_itself() {
        let mut bytes = jpeg(640, 480, &[exif(TURNED_RIGHT, &jpeg(160, 120, &[]))]);

        bytes.resize(5 << 20, 0);

        let path = written("far", &bytes);
        let plain = written("plain", &jpeg(640, 480, &[exif(TURNED_RIGHT, b"")]));

        let far = preview(&path, 128, true).unwrap();
        let too_large = preview(&path, 192, true);
        let near = preview(&path, 192, false).unwrap();
        let read_whole = preview(&plain, 192, true).unwrap();

        fs::remove_file(&path).unwrap();
        fs::remove_file(&plain).unwrap();

        assert_eq!(size_of(&far), (96, 128));
        assert!(matches!(too_large, Err(Error::TooBig { .. })));

        for pixels in [near, read_whole] {
            assert_eq!(size_of(&pixels), (144, 192));
            assert_eq!(brightness_at(&pixels, 143, 0), BRIGHT);
            assert_eq!(brightness_at(&pixels, 0, 0), GREY);
        }
    }

    #[test]
    fn a_head_that_is_cut_off_or_spoilt_anywhere_is_read_without_a_fault() {
        let whole = with_a_stored_preview([64, 48], [32, 24], &jpeg(64, 48, &[]));

        assert!(small(&whole, 16).is_some());
        assert!(small(&whole, 64).is_some());

        for length in 0..whole.len() {
            small(&whole[..length], 16);
            small(&whole[..length], 64);
        }

        for place in 0..whole.len() {
            for spoilt in [0x00, 0x7f, 0x80, 0xff] {
                let mut bytes = whole.clone();

                bytes[place] = spoilt;
                small(&bytes, 16);
                small(&bytes, 64);
            }
        }
    }

    #[test]
    fn places_and_lengths_that_lead_out_of_the_file_are_passed_over() {
        let thumbnail = exif(NOT_TURNED, &jpeg(160, 120, &[]));

        for (length, offset) in [(1, u32::MAX), (u32::MAX, 8), (2 << 20, 1 << 30), (0, 8)] {
            let index = mpf(length as usize, offset as usize);
            let bytes = jpeg(1200, 900, &[thumbnail.clone(), index]);

            assert!(small(&bytes, 256).is_none());
            assert!(small(&bytes, 128).is_some());
        }

        let huge = jpeg(160, 120, &[])
            .windows(2)
            .position(|mark| mark == [0xff, 0xc0])
            .map(|at| {
                let mut bytes = jpeg(160, 120, &[]);

                bytes[at + 5..at + 9].copy_from_slice(&[0xff; 4]);
                bytes
            })
            .unwrap();

        assert!(small(&jpeg(640, 640, &[exif(NOT_TURNED, &huge)]), 128).is_none());
    }
}
