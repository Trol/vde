use std::{
    num::NonZero,
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

pub(crate) fn in_bands<T: Send>(
    into: &mut [T],
    line: usize,
    work: impl Fn(usize, &mut [T]) + Sync,
) {
    let line = line.max(1);
    let hands = hands_for(into.len());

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

pub(crate) fn any_in_bands<T: Sync>(of: &[T], holds: impl Fn(&T) -> bool + Sync) -> bool {
    let hands = hands_for(of.len());

    if hands <= 1 {
        return of.iter().any(holds);
    }

    let found = AtomicBool::new(false);

    thread::scope(|scope| {
        for band in of.chunks(of.len().div_ceil(hands)) {
            let (holds, found) = (&holds, &found);

            scope.spawn(move || {
                if band.iter().any(holds) {
                    found.store(true, Ordering::Relaxed);
                }
            });
        }
    });

    found.into_inner()
}

fn hands_for(length: usize) -> usize {
    const MOST_HANDS: usize = 8;
    const LEAST_IN_A_BAND: usize = 1 << 18;

    thread::available_parallelism()
        .map_or(1, NonZero::get)
        .min(MOST_HANDS)
        .min(length / LEAST_IN_A_BAND)
}

#[cfg(test)]
mod tests {
    use super::{any_in_bands, in_bands};

    #[test]
    fn what_holds_is_found_wherever_it_lies() {
        const LENGTH: usize = 3 << 20;

        let mut numbers = vec![0_u8; LENGTH];

        assert!(!any_in_bands(&numbers, |number| *number != 0));

        for at in [0, LENGTH / 2, LENGTH - 1] {
            numbers[at] = 1;

            assert!(any_in_bands(&numbers, |number| *number != 0), "{at}");

            numbers[at] = 0;
        }
    }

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
