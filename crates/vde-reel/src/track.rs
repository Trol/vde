use std::time::Duration;

use crate::boxed::Bytes;

const PLAIN_LANGUAGE: u16 = 0x55c4;
pub const NOT_TURNED: [u32; 9] = [0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000];
pub const TICKS_OF_THE_WHOLE: u32 = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    pub length: u32,
    pub lasts: u32,
    pub is_key: bool,
}

#[derive(Clone, Copy, Debug)]
struct Chunk {
    at: u64,
    pieces: u32,
}

#[derive(Debug)]
pub enum Of {
    Pictures { width: u16, height: u16 },
    Sound,
}

#[derive(Debug)]
pub struct Pieces {
    pub(crate) number: u32,
    pub(crate) of: Of,
    pub(crate) ticks: u32,
    pub(crate) described: Vec<u8>,
    written: Vec<Piece>,
    chunks: Vec<Chunk>,
    lasted: u64,
    pub(crate) waiting: Vec<Piece>,
    pub(crate) bytes: Vec<u8>,
}

impl Pieces {
    pub(crate) const fn new(number: u32, of: Of, ticks: u32, described: Vec<u8>) -> Self {
        Self {
            number,
            of,
            ticks,
            described,
            written: Vec::new(),
            chunks: Vec::new(),
            lasted: 0,
            waiting: Vec::new(),
            bytes: Vec::new(),
        }
    }

    pub(crate) fn ticks_of(&self, time: Duration) -> u64 {
        (time.as_nanos() * u128::from(self.ticks) / Duration::from_secs(1).as_nanos()) as u64
    }

    pub(crate) fn takes(&mut self, bytes: &[u8], lasts: u32, is_key: bool) {
        self.bytes.extend(bytes);
        self.waiting.push(Piece {
            length: bytes.len() as u32,
            lasts,
            is_key,
        });
    }

    pub(crate) fn told_in_a_part(&self, into: &mut Bytes, data_at: u32) {
        const FROM_THE_PART: u32 = 0x2_0000;
        const WITH_ALL: u32 = 0x1 | 0x100 | 0x200 | 0x400;
        const A_KEY: u32 = 0x0200_0000;
        const NO_KEY: u32 = 0x0101_0000;

        into.put(*b"traf", |into| {
            into.put_whole(*b"tfhd", 0, FROM_THE_PART, |into| {
                into.long(self.number);
            });
            into.put_whole(*b"tfdt", 1, 0, |into| {
                into.longest(self.lasted);
            });
            into.put_whole(*b"trun", 0, WITH_ALL, |into| {
                into.long(self.waiting.len() as u32).long(data_at);

                for piece in &self.waiting {
                    into.long(piece.lasts)
                        .long(piece.length)
                        .long(if piece.is_key { A_KEY } else { NO_KEY });
                }
            });
        });
    }

    pub(crate) fn is_written(&mut self, at: u64) {
        if self.waiting.is_empty() {
            return;
        }

        self.chunks.push(Chunk {
            at,
            pieces: self.waiting.len() as u32,
        });
        self.lasted += self
            .waiting
            .iter()
            .map(|piece| u64::from(piece.lasts))
            .sum::<u64>();
        self.written.append(&mut self.waiting);
        self.bytes.clear();
    }

    pub(crate) fn lasts_of_the_whole(&self) -> u64 {
        self.lasted * u64::from(TICKS_OF_THE_WHOLE) / u64::from(self.ticks)
    }

    pub(crate) fn told(&self, into: &mut Bytes) {
        const IS_ON_AND_SHOWN: u32 = 0b11;
        const FULLY_LOUD: u16 = 0x0100;

        into.put(*b"trak", |into| {
            into.put_whole(*b"tkhd", 1, IS_ON_AND_SHOWN, |into| {
                into.longest(0)
                    .longest(0)
                    .long(self.number)
                    .long(0)
                    .longest(self.lasts_of_the_whole())
                    .nothing(8)
                    .short(0)
                    .short(0)
                    .short(match self.of {
                        Of::Pictures { .. } => 0,
                        Of::Sound => FULLY_LOUD,
                    })
                    .short(0);

                for part in NOT_TURNED {
                    into.long(part);
                }

                let (width, height) = match self.of {
                    Of::Pictures { width, height } => (width, height),
                    Of::Sound => (0, 0),
                };

                into.long(u32::from(width) << 16)
                    .long(u32::from(height) << 16);
            });
            into.put(*b"mdia", |into| self.media(into));
        });
    }

    fn media(&self, into: &mut Bytes) {
        let (kind, name): ([u8; 4], &[u8]) = match self.of {
            Of::Pictures { .. } => (*b"vide", b"pictures\0"),
            Of::Sound => (*b"soun", b"sound\0"),
        };

        into.put_whole(*b"mdhd", 1, 0, |into| {
            into.longest(0)
                .longest(0)
                .long(self.ticks)
                .longest(self.lasted)
                .short(PLAIN_LANGUAGE)
                .short(0);
        });
        into.put_whole(*b"hdlr", 0, 0, |into| {
            into.long(0).raw(&kind).nothing(12).raw(name);
        });
        into.put(*b"minf", |into| {
            match self.of {
                Of::Pictures { .. } => into.put_whole(*b"vmhd", 0, 1, |into| {
                    into.nothing(8);
                }),
                Of::Sound => into.put_whole(*b"smhd", 0, 0, |into| {
                    into.nothing(4);
                }),
            };

            into.put(*b"dinf", |into| {
                into.put_whole(*b"dref", 0, 0, |into| {
                    into.long(1).put_whole(*b"url ", 0, 1, |_| {});
                });
            });
            into.put(*b"stbl", |into| self.tables(into));
        });
    }

    fn tables(&self, into: &mut Bytes) {
        into.put_whole(*b"stsd", 0, 0, |into| {
            into.long(1).raw(&self.described);
        });

        let mut lasting: Vec<(u32, u32)> = Vec::new();

        for piece in &self.written {
            match lasting.last_mut() {
                Some((count, lasts)) if *lasts == piece.lasts => *count += 1,
                _ => lasting.push((1, piece.lasts)),
            }
        }

        into.put_whole(*b"stts", 0, 0, |into| {
            into.long(lasting.len() as u32);

            for (count, lasts) in lasting {
                into.long(count).long(lasts);
            }
        });

        if matches!(self.of, Of::Pictures { .. }) {
            let keys: Vec<u32> = (1..)
                .zip(&self.written)
                .filter(|(_, piece)| piece.is_key)
                .map(|(number, _)| number)
                .collect();

            into.put_whole(*b"stss", 0, 0, |into| {
                into.long(keys.len() as u32);

                for key in keys {
                    into.long(key);
                }
            });
        }

        into.put_whole(*b"stsc", 0, 0, |into| {
            into.long(self.chunks.len() as u32);

            for (number, chunk) in (1..).zip(&self.chunks) {
                into.long(number).long(chunk.pieces).long(1);
            }
        });
        into.put_whole(*b"stsz", 0, 0, |into| {
            into.long(0).long(self.written.len() as u32);

            for piece in &self.written {
                into.long(piece.length);
            }
        });
        into.put_whole(*b"co64", 0, 0, |into| {
            into.long(self.chunks.len() as u32);

            for chunk in &self.chunks {
                into.longest(chunk.at);
            }
        });
    }
}
