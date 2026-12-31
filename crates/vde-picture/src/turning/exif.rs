use crate::{
    shot::{Tag, Tiff},
    turn::{Side, Turn},
};

const ORIENTATION: u16 = 0x0112;
const SHORT: u16 = 3;
const ENTRY: usize = 12;

pub(super) fn turned(tiff: &[u8], side: Side) -> Option<Vec<u8>> {
    oriented(tiff, |turn| turn.then(side))
}

pub(super) fn stood_up(tiff: &[u8]) -> Option<Vec<u8>> {
    oriented(tiff, |_| Turn::default())
}

pub(super) fn minimal(turn: Turn) -> Vec<u8> {
    let [low, high] = turn.orientation().to_le_bytes();
    let [tag_low, tag_high] = ORIENTATION.to_le_bytes();

    [
        &b"II*\0\x08\0\0\0"[..],
        &[1, 0],
        &[tag_low, tag_high, 3, 0, 1, 0, 0, 0, low, high, 0, 0],
        &[0; 4],
    ]
    .concat()
}

fn oriented(tiff: &[u8], new: impl Fn(Turn) -> Turn) -> Option<Vec<u8>> {
    let (read, first) = Tiff::of(tiff)?;

    let at = first as usize;
    let tags = read.tags(first);
    let count = usize::from(read.short(at)?);
    let entries_end = at.checked_add(2 + count * ENTRY)?;

    (tags.len() == count && entries_end <= tiff.len()).then_some(())?;

    let mut bytes = tiff.to_vec();

    if let Some(place) = place_of_the_orientation(&tags) {
        rewrite(&mut bytes, &read, at, place, &tags[place], &new);

        if let Some(second) = read.after(first) {
            let tags = read.tags(second);

            if let Some(place) = place_of_the_orientation(&tags) {
                rewrite(
                    &mut bytes,
                    &read,
                    second as usize,
                    place,
                    &tags[place],
                    &new,
                );
            }
        }

        return Some(bytes);
    }

    let place = tags
        .iter()
        .position(|tag| tag.number > ORIENTATION)
        .unwrap_or(count);
    let next = read.long(entries_end).unwrap_or_default();
    let entries = &tiff[at + 2..entries_end];

    if bytes.len() % 2 == 1 {
        bytes.push(0);
    }

    let directory = u32::try_from(bytes.len()).ok()?;

    bytes.extend(read.short_bytes(u16::try_from(count + 1).ok()?));
    bytes.extend(&entries[..place * ENTRY]);
    bytes.extend(entry(&read, new(Turn::default())));
    bytes.extend(&entries[place * ENTRY..]);
    bytes.extend(read.long_bytes(next));
    bytes[4..8].copy_from_slice(&read.long_bytes(directory));
    Some(bytes)
}

fn place_of_the_orientation(tags: &[Tag]) -> Option<usize> {
    tags.iter().position(|tag| tag.number == ORIENTATION)
}

fn rewrite(
    bytes: &mut [u8],
    read: &Tiff,
    directory: usize,
    place: usize,
    tag: &Tag,
    new: &impl Fn(Turn) -> Turn,
) {
    let start = directory + 2 + place * ENTRY;
    let old = read.whole(tag).map(Turn::of).unwrap_or_default();

    if let Some(into) = bytes.get_mut(start..start + ENTRY) {
        into.copy_from_slice(&entry(read, new(old)));
    }
}

fn entry(read: &Tiff, turn: Turn) -> [u8; ENTRY] {
    let [a, b] = read.short_bytes(ORIENTATION);
    let [c, d] = read.short_bytes(SHORT);
    let [e, f, g, h] = read.long_bytes(1);
    let [i, j] = read.short_bytes(turn.orientation());

    [a, b, c, d, e, f, g, h, i, j, 0, 0]
}
