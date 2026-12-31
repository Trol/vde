use crate::{
    cta,
    edid::{BLOCK, Refreshes, adds_up},
};

const HEADER_LENGTH: usize = 4;
const CHECKSUM_LENGTH: usize = 1;
const VIDEO_TIMING_RANGE: u8 = 0x09;
const DYNAMIC_VIDEO_TIMING_RANGE: u8 = 0x25;
const ADAPTIVE_SYNC: u8 = 0x2b;
const CTA_DATA_BLOCKS: u8 = 0x81;

#[derive(Default)]
pub(crate) struct Parsed {
    pub adaptive_sync: Option<Refreshes>,
    pub limits: Option<Refreshes>,
    pub cta: cta::Parsed,
}

pub(crate) fn parsed(block: &[u8; BLOCK]) -> Parsed {
    let mut found = Parsed::default();
    let payload_length = usize::from(block[2]);
    let section_end = 1 + HEADER_LENGTH + payload_length + CHECKSUM_LENGTH;

    let Some(section) = block[..BLOCK - 1].get(1..section_end) else {
        return found;
    };

    if !adds_up(section) {
        return found;
    }

    let major = block[1] >> 4;
    let mut left = &section[HEADER_LENGTH..HEADER_LENGTH + payload_length];

    while let Some(([tag, revision, length], rest)) = left.split_first_chunk::<3>() {
        let Some((payload, after)) = rest.split_at_checked(usize::from(*length)) else {
            break;
        };

        match (major, *tag) {
            (2, ADAPTIVE_SYNC) => {
                found.adaptive_sync = found
                    .adaptive_sync
                    .or_else(|| adaptive_sync_in(*revision, payload));
            }

            (1, VIDEO_TIMING_RANGE) => {
                found.limits = found.limits.or_else(|| video_timing_range_in(payload));
            }

            (2, DYNAMIC_VIDEO_TIMING_RANGE) => {
                found.limits = found
                    .limits
                    .or_else(|| dynamic_video_timing_range_in(*revision, payload));
            }

            (2, CTA_DATA_BLOCKS) => found.cta.read(payload),

            _ => {}
        }

        left = after;
    }

    found
}

fn adaptive_sync_in(revision: u8, payload: &[u8]) -> Option<Refreshes> {
    let descriptor_size = 6 + usize::from((revision >> 4) & 0b111);

    payload
        .chunks_exact(descriptor_size)
        .find_map(|descriptor| {
            let least = u16::from(descriptor[2]);
            let most = 1 + u16::from(descriptor[3]) + (u16::from(descriptor[4] & 0b11) << 8);

            Refreshes::between(least, most)
        })
}

fn video_timing_range_in(payload: &[u8]) -> Option<Refreshes> {
    if payload.len() != 15 {
        return None;
    }

    Refreshes::between(u16::from(payload[10]), u16::from(payload[11]))
}

fn dynamic_video_timing_range_in(revision: u8, payload: &[u8]) -> Option<Refreshes> {
    if payload.len() != 9 {
        return None;
    }

    let least = u16::from(payload[6]);
    let high = if revision & 0b111 != 0 {
        u16::from(payload[8] & 0b11) << 8
    } else {
        0
    };
    let most = u16::from(payload[7]) | high;

    Refreshes::between(least, most)
}
