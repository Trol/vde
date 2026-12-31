use crate::{
    moving::size_in_the_stream,
    parts::{self, Part, append_to_a_riff},
    shot::EXIF,
    turn::{Side, Turn},
    turning::exif,
};

const HAS_EXIF: u8 = 0x08;
const HAS_ALPHA: u8 = 0x10;

pub(super) fn turned(bytes: &[u8], side: Side) -> Option<Vec<u8>> {
    let [_, _, _, _, a, b, c, d] = *bytes.first_chunk::<8>()?;

    let end = (u32::from_le_bytes([a, b, c, d]) as usize).checked_add(8)?;
    let riff = bytes.get(..end)?;
    let parts: Vec<Part> = parts::of_a_riff(riff, 12).collect();

    parts.iter().all(|part| part.is_whole).then_some(())?;

    let first = parts.first()?;
    let mut header = match &first.kind {
        b"VP8X" => riff[first.body.clone()].first_chunk::<10>()?.to_owned(),
        kind => header_for(*kind, &riff[first.body.clone()])?,
    };
    let exif = parts.iter().find(|part| &part.kind == b"EXIF");
    let exif_body = match exif {
        Some(part) => {
            let body = &riff[part.body.clone()];
            let prefix = if body.starts_with(EXIF) {
                EXIF.len()
            } else {
                0
            };

            [&body[..prefix], &exif::turned(&body[prefix..], side)?].concat()
        }

        None => exif::minimal(Turn::default().then(side)),
    };
    let mut turned = [&riff[..8], b"WEBP"].concat();
    let mut is_placed = false;

    header[0] |= HAS_EXIF;
    append_to_a_riff(&mut turned, *b"VP8X", &header);

    for part in &parts {
        match &part.kind {
            b"VP8X" => {}

            b"EXIF" => {
                if !std::mem::replace(&mut is_placed, true) {
                    append_to_a_riff(&mut turned, *b"EXIF", &exif_body);
                }
            }

            b"XMP " if exif.is_none() && !is_placed => {
                append_to_a_riff(&mut turned, *b"EXIF", &exif_body);
                append_to_a_riff(&mut turned, part.kind, &riff[part.body.clone()]);
                is_placed = true;
            }

            kind => append_to_a_riff(&mut turned, *kind, &riff[part.body.clone()]),
        }
    }

    if !is_placed {
        append_to_a_riff(&mut turned, *b"EXIF", &exif_body);
    }

    let length = u32::try_from(turned.len() - 8).ok()?;

    turned[4..8].copy_from_slice(&length.to_le_bytes());
    turned.extend(&bytes[end..]);
    Some(turned)
}

fn header_for(kind: [u8; 4], body: &[u8]) -> Option<[u8; 10]> {
    let (width, height) = size_in_the_stream(kind, body)?;

    let flags = match (&kind, body.get(4)) {
        (b"VP8L", Some(last)) if last & HAS_ALPHA != 0 => HAS_ALPHA,
        _ => 0,
    };
    let [a, b, c, _] = u32::try_from(width.checked_sub(1)?).ok()?.to_le_bytes();
    let [d, e, f, _] = u32::try_from(height.checked_sub(1)?).ok()?.to_le_bytes();

    Some([flags, 0, 0, 0, a, b, c, d, e, f])
}
