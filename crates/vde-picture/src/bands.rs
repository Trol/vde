use std::{num::NonZero, thread};

pub(crate) fn in_bands<T: Send>(
    into: &mut [T],
    line: usize,
    work: impl Fn(usize, &mut [T]) + Sync,
) {
    const MOST_HANDS: usize = 8;
    const LEAST_IN_A_BAND: usize = 1 << 18;

    let line = line.max(1);
    let hands = thread::available_parallelism()
        .map_or(1, NonZero::get)
        .min(MOST_HANDS)
        .min(into.len() / LEAST_IN_A_BAND);

    if hands <= 1 {
        work(0, into);
        return;
    }

    let lines = into.len().div_ceil(line).div_ceil(hands);

    thread::scope(|scope| {
        for (place, band) in into.chunks_mut(lines * line).enumerate() {
            let work = &work;

            scope.spawn(move || work(place * lines, band));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::in_bands;

    #[test]
    fn every_line_is_met_once_and_knows_which_it_is() {
        const LINE: usize = 1031;

        for length in [0, LINE, 3 << 20] {
            let mut numbers = vec![0; length];

            in_bands(&mut numbers, LINE, |first, band| {
                for (place, number) in band.iter_mut().enumerate() {
                    *number += first * LINE + place + 1;
                }
            });

            assert!(numbers.iter().copied().eq(1..=length), "{length}");
        }
    }
}
