use crate::cutting::huffman::{BitReader, Reading};

pub(super) type Block = [i16; 64];

#[derive(Clone, Debug)]
pub(super) struct Plane {
    pub(super) across: usize,
    pub(super) seen: (usize, usize),
    pub(super) sampling: (usize, usize),
    pub(super) blocks: Vec<Block>,
}

#[derive(Debug)]
pub(super) struct Part<'a> {
    pub(super) plane: usize,
    pub(super) first_values: Option<&'a Reading>,
    pub(super) other_values: Option<&'a Reading>,
}

#[derive(Debug)]
pub(super) struct Scan<'a> {
    pub(super) parts: Vec<Part<'a>>,
    pub(super) first: usize,
    pub(super) last: usize,
    pub(super) is_refining: bool,
    pub(super) shift: u32,
    pub(super) is_progressive: bool,
}

#[derive(Debug)]
struct Decoding<'a> {
    bits: BitReader<'a>,
    predicted: [i32; 4],
    ended_blocks: u32,
}

impl Decoding<'_> {
    fn value(&mut self, length: u8) -> Option<i32> {
        let value = self.bits.take(u32::from(length))?.cast_signed();

        Some(if length > 0 && value < 1 << (length - 1) {
            value - (1 << length) + 1
        } else {
            value
        })
    }

    fn first_value(
        &mut self,
        block: &mut Block,
        table: &Reading,
        part: usize,
        shift: u32,
    ) -> Option<()> {
        let length = self.bits.symbol(table)?;

        (length <= 15).then_some(())?;

        self.predicted[part] = self.predicted[part].checked_add(self.value(length)?)?;
        block[0] = i16::try_from(self.predicted[part].checked_mul(1 << shift)?).ok()?;
        Some(())
    }

    fn other_values(&mut self, block: &mut Block, table: &Reading, scan: &Scan<'_>) -> Option<()> {
        if self.ended_blocks > 0 {
            self.ended_blocks -= 1;
            return Some(());
        }

        let mut at = scan.first.max(1);

        while at <= scan.last {
            let symbol = self.bits.symbol(table)?;
            let (zeros, length) = (usize::from(symbol >> 4), symbol & 15);

            if length > 0 {
                at += zeros;

                (at <= scan.last).then_some(())?;
                block[at] =
                    i16::try_from(self.value(length)?.checked_mul(1 << scan.shift)?).ok()?;
                at += 1;
            } else if zeros == 15 {
                at += 16;
            } else {
                if scan.is_progressive {
                    self.ended_blocks = (1 << zeros) + self.bits.take(zeros as u32)? - 1;
                }

                break;
            }
        }

        Some(())
    }

    fn refined_values(
        &mut self,
        block: &mut Block,
        table: &Reading,
        scan: &Scan<'_>,
    ) -> Option<()> {
        let one = 1_i16 << scan.shift;
        let mut at = scan.first;

        while self.ended_blocks == 0 && at <= scan.last {
            let symbol = self.bits.symbol(table)?;
            let (mut zeros, length) = (symbol >> 4, symbol & 15);

            let new = match length {
                0 if zeros < 15 => {
                    self.ended_blocks = (1 << zeros) + self.bits.take(u32::from(zeros))?;
                    break;
                }

                0 => 0,

                1 => {
                    if self.bits.take(1)? == 1 {
                        one
                    } else {
                        -one
                    }
                }

                _ => return None,
            };

            while at <= scan.last {
                if block[at] != 0 {
                    self.correct(&mut block[at], one)?;
                } else if zeros == 0 {
                    break;
                } else {
                    zeros -= 1;
                }

                at += 1;
            }

            if new != 0 {
                (at <= scan.last).then_some(())?;
                block[at] = new;
            }

            at += 1;
        }

        if self.ended_blocks > 0 {
            for value in block.get_mut(at..=scan.last).unwrap_or_default() {
                if *value != 0 {
                    self.correct(value, one)?;
                }
            }

            self.ended_blocks -= 1;
        }

        Some(())
    }

    fn correct(&mut self, value: &mut i16, one: i16) -> Option<()> {
        if self.bits.take(1)? == 1 && *value & one == 0 {
            *value = value.checked_add(if *value >= 0 { one } else { -one })?;
        }

        Some(())
    }

    fn block(&mut self, block: &mut Block, scan: &Scan<'_>, part: usize) -> Option<()> {
        let Part {
            first_values,
            other_values,
            ..
        } = &scan.parts[part];

        if scan.first == 0 {
            if scan.is_refining {
                block[0] |= (self.bits.take(1)? as i16) << scan.shift;
            } else {
                self.first_value(block, (*first_values)?, part, scan.shift)?;
            }
        }

        if scan.last == 0 {
            return Some(());
        }

        if scan.is_refining {
            self.refined_values(block, (*other_values)?, scan)
        } else {
            self.other_values(block, (*other_values)?, scan)
        }
    }
}

pub(super) fn decoded(
    scan: &Scan<'_>,
    planes: &mut [Plane],
    mcus: (usize, usize),
    interval: usize,
    bytes: &[u8],
    at: usize,
) -> Option<usize> {
    const FIRST_RESTART: u8 = 0xd0;

    let is_alone = scan.parts.len() == 1;
    let (across, down) = if is_alone {
        planes[scan.parts[0].plane].seen
    } else {
        mcus
    };
    let mut decoding = Decoding {
        bits: BitReader::at(bytes, at),
        predicted: [0; 4],
        ended_blocks: 0,
    };

    for mcu in 0..across * down {
        if interval > 0 && mcu > 0 && mcu % interval == 0 {
            let mut marker = decoding.bits.marker()?;

            while bytes.get(marker + 1) == Some(&0xff) {
                marker += 1;
            }

            let restart = FIRST_RESTART + ((mcu / interval - 1) % 8) as u8;

            (bytes.get(marker + 1) == Some(&restart)).then_some(())?;

            decoding = Decoding {
                bits: BitReader::at(bytes, marker + 2),
                predicted: [0; 4],
                ended_blocks: 0,
            };
        }

        let (column, row) = (mcu % across, mcu / across);

        for (number, part) in scan.parts.iter().enumerate() {
            let plane = &mut planes[part.plane];
            let (wide, tall) = if is_alone { (1, 1) } else { plane.sampling };

            for below in 0..tall {
                for beside in 0..wide {
                    let place = (row * tall + below) * plane.across + column * wide + beside;

                    decoding.block(plane.blocks.get_mut(place)?, scan, number)?;
                }
            }
        }
    }

    decoding.bits.marker()
}
