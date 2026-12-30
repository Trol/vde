use crate::error::{Error, Result};

const BLOCK: usize = 128;
const HEADER: [u8; 8] = [0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00];
const GAMMA: usize = 23;
const GAMMA_UNSAID: u8 = 0xff;
const CHROMATICITY: usize = 25;
const DESCRIPTORS: [usize; 4] = [54, 72, 90, 108];
const DESCRIPTOR: usize = 18;
const NAME: u8 = 0xfc;
const RANGES: u8 = 0xfd;
const CTA_EXTENSION: u8 = 0x02;
const CTA_BLOCKS: usize = 4;
const EXTENDED: u8 = 7;
const HDR_STATIC_METADATA: u8 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refreshes {
    pub least: u16,
    pub most: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HdrLight {
    pub takes_pq: bool,
    pub most_nits: Option<f64>,
    pub least_nits: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edid {
    pub name: Option<String>,
    pub gamma: Option<f64>,
    pub red_green_blue_white: [(f64, f64); 4],
    pub refreshes: Option<Refreshes>,
    pub hdr: Option<HdrLight>,
}

impl Edid {
    pub fn parsed(bytes: &[u8]) -> Result<Self> {
        let (blocks, rest) = bytes.as_chunks::<BLOCK>();

        let Some((base, extensions)) = blocks.split_first().filter(|_| rest.is_empty()) else {
            return Err(Error::Length {
                length: bytes.len(),
            });
        };

        if !base.starts_with(&HEADER) {
            return Err(Error::Header);
        }

        if !adds_up(base) {
            return Err(Error::Checksum);
        }

        Ok(Self {
            name: described(base, NAME).map(name_in),
            gamma: gamma_in(base[GAMMA]),
            red_green_blue_white: chromaticities_in(base),
            refreshes: described(base, RANGES).and_then(refreshes_in),
            hdr: extensions
                .iter()
                .filter(|block| block[0] == CTA_EXTENSION && adds_up(block))
                .find_map(hdr_in),
        })
    }
}

fn adds_up(block: &[u8; BLOCK]) -> bool {
    block.iter().copied().fold(0, u8::wrapping_add) == 0
}

fn gamma_in(stored: u8) -> Option<f64> {
    (stored != GAMMA_UNSAID).then(|| (f64::from(stored) + 100.0) / 100.0)
}

fn chromaticities_in(base: &[u8; BLOCK]) -> [(f64, f64); 4] {
    const HIGH_PARTS: usize = CHROMATICITY + 2;

    let low_parts = u16::from_be_bytes([base[CHROMATICITY], base[CHROMATICITY + 1]]);
    let coordinate = |index: usize| {
        let low = low_parts >> (14 - 2 * index) & 0b11;
        let high = u16::from(base[HIGH_PARTS + index]) << 2;

        f64::from(high | low) / 1024.0
    };

    [0, 2, 4, 6].map(|index| (coordinate(index), coordinate(index + 1)))
}

fn described(base: &[u8; BLOCK], tag: u8) -> Option<&[u8]> {
    DESCRIPTORS
        .into_iter()
        .map(|at| &base[at..at + DESCRIPTOR])
        .find(|descriptor| descriptor[..4] == [0, 0, 0, tag])
}

fn name_in(descriptor: &[u8]) -> String {
    const TEXT: usize = 5;
    const END: u8 = b'\n';

    let text: Vec<u8> = descriptor[TEXT..]
        .iter()
        .copied()
        .take_while(|letter| *letter != END)
        .collect();

    String::from_utf8_lossy(&text).trim_end().to_owned()
}

fn refreshes_in(descriptor: &[u8]) -> Option<Refreshes> {
    const OFFSET: u16 = 255;
    const MOST_IS_OFFSET: u8 = 0b10;
    const BOTH_ARE_OFFSET: u8 = 0b11;

    let offsets = descriptor[4] & BOTH_ARE_OFFSET;
    let offset_if = |is_offset: bool| if is_offset { OFFSET } else { 0 };

    let least = u16::from(descriptor[5]) + offset_if(offsets == BOTH_ARE_OFFSET);
    let most = u16::from(descriptor[6]) + offset_if(offsets & MOST_IS_OFFSET != 0);

    (least > 0 && least <= most).then_some(Refreshes { least, most })
}

fn hdr_in(block: &[u8; BLOCK]) -> Option<HdrLight> {
    let end = usize::from(block[2]);
    let mut left = block.get(CTA_BLOCKS..end)?;

    while let Some((header, rest)) = left.split_first() {
        let (data, after) = rest.split_at_checked(usize::from(header & 0b1_1111))?;

        if header >> 5 == EXTENDED && data.first() == Some(&HDR_STATIC_METADATA) {
            return light_in(&data[1..]);
        }

        left = after;
    }

    None
}

fn light_in(data: &[u8]) -> Option<HdrLight> {
    const PQ: u8 = 0b100;

    let stored = |index: usize| data.get(index).copied().filter(|stored| *stored != 0);
    let most_nits = stored(2).map(|stored| 50.0 * 2_f64.powf(f64::from(stored) / 32.0));
    let least_nits = most_nits
        .zip(stored(4))
        .map(|(most, stored)| most * (f64::from(stored) / 255.0).powi(2) / 100.0);

    Some(HdrLight {
        takes_pq: data.first()? & PQ != 0,
        most_nits,
        least_nits,
    })
}

#[cfg(test)]
mod tests {
    use super::{BLOCK, Edid, HEADER, HdrLight, Refreshes};
    use crate::Error;

    const SRGB_CHROMATICITIES: [u8; 10] =
        [0xee, 0x91, 0xa3, 0x54, 0x4c, 0x99, 0x26, 0x0f, 0x50, 0x54];

    fn summed(mut block: [u8; BLOCK]) -> [u8; BLOCK] {
        let sum = block[..BLOCK - 1].iter().copied().fold(0, u8::wrapping_add);

        block[BLOCK - 1] = sum.wrapping_neg();
        block
    }

    fn base() -> [u8; BLOCK] {
        let mut block = [0; BLOCK];

        block[..8].copy_from_slice(&HEADER);
        block[23] = 120;
        block[25..35].copy_from_slice(&SRGB_CHROMATICITIES);
        block[54..61].copy_from_slice(&[0, 0, 0, 0xfd, 0b10, 48, 25]);
        block[72..82].copy_from_slice(b"\0\0\0\xfc\0Test\n");
        block[126] = 1;

        summed(block)
    }

    fn extension() -> [u8; BLOCK] {
        let mut block = [0; BLOCK];

        block[..3].copy_from_slice(&[0x02, 3, 13]);
        block[4..6].copy_from_slice(&[0x41, 0x10]);
        block[6..13].copy_from_slice(&[0xe6, 6, 0b101, 1, 96, 64, 0]);

        summed(block)
    }

    #[test]
    fn a_display_says_its_name_colours_refresh_and_light() {
        let edid = Edid::parsed(&[base(), extension()].concat()).unwrap();
        let [red, .., white] = edid.red_green_blue_white;

        assert_eq!(edid.name.as_deref(), Some("Test"));
        assert_eq!(edid.gamma, Some(2.2));
        assert_eq!(
            edid.refreshes,
            Some(Refreshes {
                least: 48,
                most: 280,
            })
        );
        assert_eq!(
            edid.hdr,
            Some(HdrLight {
                takes_pq: true,
                most_nits: Some(400.0),
                least_nits: None,
            })
        );

        for (found, wanted) in [(red, (0.64, 0.33)), (white, (0.3127, 0.329))] {
            assert!((found.0 - wanted.0).abs() < 1e-3, "{found:?}");
            assert!((found.1 - wanted.1).abs() < 1e-3, "{found:?}");
        }
    }

    #[test]
    fn a_damaged_edid_is_refused_by_what_is_wrong_with_it() {
        let mut headless = base();
        let mut flipped = base();

        headless[0] = 1;
        flipped[40] ^= 1;

        assert_eq!(Edid::parsed(&[]), Err(Error::Length { length: 0 }));
        assert_eq!(
            Edid::parsed(&base()[..100]),
            Err(Error::Length { length: 100 })
        );
        assert_eq!(Edid::parsed(&headless), Err(Error::Header));
        assert_eq!(Edid::parsed(&flipped), Err(Error::Checksum));
    }

    #[test]
    fn no_byte_of_an_edid_can_make_the_reading_of_it_panic() {
        let sound = [base(), extension()];

        for at in 0..2 * BLOCK {
            for value in 0..=u8::MAX {
                let mut blocks = sound;

                blocks[at / BLOCK][at % BLOCK] = value;

                let _ = Edid::parsed(&blocks.map(summed).concat());
            }
        }
    }
}
