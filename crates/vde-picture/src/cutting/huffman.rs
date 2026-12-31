const LONGEST: usize = 16;

#[derive(Clone, Debug)]
pub(super) struct Reading(Vec<(u8, u8)>);

#[derive(Clone, Debug)]
pub(super) struct Writing {
    codes: [(u16, u8); 256],
    pub(super) table: Vec<u8>,
}

#[derive(Debug)]
pub(super) struct BitReader<'a> {
    bytes: &'a [u8],
    at: usize,
    held: u64,
    count: u32,
    padded: u32,
}

#[derive(Debug, Default)]
pub(super) struct BitWriter {
    pub(super) bytes: Vec<u8>,
    held: u64,
    count: u32,
}

impl Reading {
    pub(super) fn of(counts: &[u8; LONGEST], symbols: &[u8]) -> Option<Self> {
        let mut table = vec![(0, 0); 1 << LONGEST];
        let mut symbols = symbols.iter();
        let mut code = 0_usize;

        for (length, count) in (1..=LONGEST).zip(counts) {
            for _ in 0..*count {
                let spread = 1 << (LONGEST - length);

                table
                    .get_mut(code * spread..(code + 1) * spread)?
                    .fill((*symbols.next()?, length as u8));
                code += 1;
            }

            code *= 2;
        }

        Some(Self(table))
    }
}

impl Writing {
    pub(super) fn fitted(seen: &[u32; 256]) -> Self {
        let lengths = lengths_for(seen);
        let mut counts = [0_u8; LONGEST];
        let mut symbols = Vec::new();
        let mut codes = [(0, 0); 256];
        let mut code = 0_u16;

        for length in 1..=LONGEST {
            for (symbol, of_it) in lengths.iter().enumerate() {
                if *of_it == length {
                    counts[length - 1] += 1;
                    symbols.push(symbol as u8);
                    codes[symbol] = (code, length as u8);
                    code = code.wrapping_add(1);
                }
            }

            code = code.wrapping_shl(1);
        }

        Self {
            codes,
            table: [&counts[..], &symbols].concat(),
        }
    }
}

impl<'a> BitReader<'a> {
    pub(super) fn at(bytes: &'a [u8], at: usize) -> Self {
        Self {
            bytes,
            at,
            held: 0,
            count: 0,
            padded: 0,
        }
    }

    pub(super) fn take(&mut self, length: u32) -> Option<u32> {
        if length == 0 {
            return Some(0);
        }

        let value = self.peek(length);

        self.skip(length)?;
        Some(value)
    }

    pub(super) fn symbol(&mut self, table: &Reading) -> Option<u8> {
        let (symbol, length) = table.0[self.peek(LONGEST as u32) as usize];

        (length > 0).then_some(())?;
        self.skip(u32::from(length))?;
        Some(symbol)
    }

    pub(super) fn marker(&mut self) -> Option<usize> {
        self.fill();

        let is_at_one = self.count - self.padded < 8 && self.bytes.get(self.at) == Some(&0xff);

        is_at_one.then_some(self.at)
    }

    fn peek(&mut self, length: u32) -> u32 {
        if self.count < length {
            self.fill();
        }

        ((self.held >> (self.count - length)) & ((1 << length) - 1)) as u32
    }

    fn skip(&mut self, length: u32) -> Option<()> {
        self.count -= length;
        (self.count >= self.padded).then_some(())
    }

    fn fill(&mut self) {
        while self.count <= 56 {
            let byte = match (self.bytes.get(self.at), self.bytes.get(self.at + 1)) {
                (Some(0xff), Some(0)) => {
                    self.at += 2;
                    Some(0xff)
                }

                (Some(0xff) | None, _) => None,

                (Some(byte), _) => {
                    self.at += 1;
                    Some(*byte)
                }
            };

            self.held = self.held << 8 | u64::from(byte.unwrap_or_default());
            self.count += 8;
            self.padded += if byte.is_none() { 8 } else { 0 };
        }
    }
}

impl BitWriter {
    pub(super) fn after(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            ..Self::default()
        }
    }

    pub(super) fn symbol(&mut self, table: &Writing, symbol: u8) {
        let (code, length) = table.codes[usize::from(symbol)];

        self.put(u32::from(code), u32::from(length));
    }

    pub(super) fn put(&mut self, value: u32, length: u32) {
        self.held = self.held << length | u64::from(value) & ((1 << length) - 1);
        self.count += length;

        while self.count >= 8 {
            self.count -= 8;

            let byte = (self.held >> self.count) as u8;

            self.bytes.push(byte);

            if byte == 0xff {
                self.bytes.push(0);
            }
        }
    }

    pub(super) fn finish(&mut self) {
        let left = (8 - self.count) % 8;

        self.put(u32::MAX, left);
    }
}

fn lengths_for(seen: &[u32; 256]) -> [usize; 256] {
    const NEVER_ALL_ONES: usize = 256;
    const DEEPEST: usize = NEVER_ALL_ONES;

    let mut weights = [0_u64; NEVER_ALL_ONES + 1];
    let mut depths = [0_usize; NEVER_ALL_ONES + 1];
    let mut next = [None; NEVER_ALL_ONES + 1];

    for (weight, seen) in weights.iter_mut().zip(seen) {
        *weight = u64::from(*seen);
    }

    weights[NEVER_ALL_ONES] = 1;

    loop {
        let lightest = |but: Option<usize>| {
            (0..=NEVER_ALL_ONES)
                .filter(|at| weights[*at] > 0 && Some(*at) != but)
                .min_by_key(|at| (weights[*at], NEVER_ALL_ONES - at))
        };
        let Some(one) = lightest(None) else {
            break;
        };

        let Some(other) = lightest(Some(one)) else {
            break;
        };

        weights[one] += weights[other];
        weights[other] = 0;

        let mut at = one;

        loop {
            depths[at] += 1;

            let Some(following) = next[at] else {
                break;
            };

            at = following;
        }

        next[at] = Some(other);

        let mut joined = Some(other);

        while let Some(at) = joined {
            depths[at] += 1;
            joined = next[at];
        }
    }

    let mut of_depth = [0_usize; DEEPEST + 1];

    for depth in depths.iter().filter(|depth| **depth > 0) {
        of_depth[*depth] += 1;
    }

    for depth in (LONGEST + 1..=DEEPEST).rev() {
        while of_depth[depth] > 0 {
            let mut shorter = depth - 2;

            while of_depth[shorter] == 0 {
                shorter -= 1;
            }

            of_depth[depth] -= 2;
            of_depth[depth - 1] += 1;
            of_depth[shorter + 1] += 2;
            of_depth[shorter] -= 1;
        }
    }

    if let Some(deepest) = (1..=LONGEST).rev().find(|depth| of_depth[*depth] > 0) {
        of_depth[deepest] -= 1;
    }

    let mut by_depth: Vec<usize> = (0..NEVER_ALL_ONES).filter(|at| depths[*at] > 0).collect();
    let mut lengths = [0; 256];

    by_depth.sort_by_key(|at| (depths[*at], *at));

    let fitted = (1..=LONGEST).flat_map(|length| std::iter::repeat_n(length, of_depth[length]));

    for (symbol, length) in by_depth.into_iter().zip(fitted) {
        lengths[symbol] = length;
    }

    lengths
}

#[cfg(test)]
mod tests {
    use super::{BitReader, BitWriter, Reading, Writing};

    #[test]
    fn what_is_written_with_fitted_tables_is_read_back() {
        let mut skewed = [0_u32; 256];
        let (mut one, mut other) = (1, 1);

        for seen in skewed.iter_mut().take(30) {
            *seen = one;
            (one, other) = (other, one + other);
        }

        let mut even = [0; 256];

        even.iter_mut().for_each(|seen| *seen = 1);

        let mut only_one = [0; 256];

        only_one[7] = 9;

        for seen in [skewed, even, only_one] {
            let writing = Writing::fitted(&seen);
            let (counts, symbols) = writing.table.split_first_chunk::<16>().unwrap();

            let reading = Reading::of(counts, symbols).unwrap();
            let used: Vec<u8> = (0..=255).filter(|at| seen[usize::from(*at)] > 0).collect();
            let mut written = BitWriter::default();

            for symbol in &used {
                written.symbol(&writing, *symbol);
                written.put(u32::from(*symbol), 11);
            }

            written.finish();
            written.bytes.extend([0xff, 0xd9]);

            let mut read = BitReader::at(&written.bytes, 0);

            for symbol in &used {
                assert_eq!(read.symbol(&reading), Some(*symbol));
                assert_eq!(read.take(11), Some(u32::from(*symbol)));
            }

            assert_eq!(read.marker(), Some(written.bytes.len() - 2));
        }
    }

    #[test]
    fn a_table_with_more_codes_than_fit_and_bits_past_the_end_are_refused() {
        let mut counts = [0; 16];

        counts[0] = 3;

        assert!(Reading::of(&counts, &[1, 2, 3]).is_none());

        counts[0] = 2;

        assert!(Reading::of(&counts, &[1]).is_none());
        assert_eq!(BitReader::at(&[0xab], 0).take(9), None);
        assert_eq!(BitReader::at(&[0xab, 0xff, 0xd9], 0).take(9), None);
    }
}
