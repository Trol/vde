const FORMAT: usize = 4;
const LAYOUT: usize = 24;
const FORMATS_OF_A_LAYOUT: u32 = 64;

pub(crate) fn modifiers_of(format: u32, blob: &[u8]) -> Option<Vec<u64>> {
    let [_, _, formats, formats_at, layouts, layouts_at] = words(blob.first_chunk::<24>()?);

    let place = blob
        .get(formats_at as usize..)?
        .get(..(formats as usize).checked_mul(FORMAT)?)?
        .as_chunks::<FORMAT>()
        .0
        .iter()
        .position(|known| u32::from_ne_bytes(*known) == format)?;
    let place = u32::try_from(place).ok()?;

    let found = blob
        .get(layouts_at as usize..)?
        .get(..(layouts as usize).checked_mul(LAYOUT)?)?
        .as_chunks::<LAYOUT>()
        .0
        .iter()
        .filter_map(|layout| {
            let [low, high, first, _, modifier_low, modifier_high] = words(layout);
            let bit = place
                .checked_sub(first)
                .filter(|bit| *bit < FORMATS_OF_A_LAYOUT)?;

            (joined(low, high) & 1 << bit != 0).then(|| joined(modifier_low, modifier_high))
        })
        .collect();

    Some(found)
}

fn words(bytes: &[u8; 24]) -> [u32; 6] {
    let mut words = [0; 6];

    for (word, bytes) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *word = u32::from_ne_bytes(*bytes);
    }

    words
}

const fn joined(low: u32, high: u32) -> u64 {
    if cfg!(target_endian = "little") {
        (high as u64) << 32 | low as u64
    } else {
        (low as u64) << 32 | high as u64
    }
}

#[cfg(test)]
mod tests {
    use super::modifiers_of;

    const WANTED: u32 = 7;
    const TILED: u64 = 0x0200_0000_0000_0001;

    fn blob(formats: &[u32], layouts: &[(u64, u32, u64)]) -> Vec<u8> {
        let formats_at = 24;
        let layouts_at = formats_at + formats.len() * 4;

        let header = [
            1,
            0,
            formats.len() as u32,
            formats_at as u32,
            layouts.len() as u32,
            layouts_at as u32,
        ];

        let mut blob: Vec<u8> = header
            .iter()
            .chain(formats)
            .flat_map(|word| word.to_ne_bytes())
            .collect();

        for (formats, first, modifier) in layouts {
            blob.extend(formats.to_ne_bytes());
            blob.extend(first.to_ne_bytes());
            blob.extend(0_u32.to_ne_bytes());
            blob.extend(modifier.to_ne_bytes());
        }

        blob
    }

    #[test]
    fn only_the_layouts_that_go_with_the_format_are_found() {
        let told = blob(
            &[3, WANTED],
            &[(0b11, 0, 0), (0b01, 0, 5), (0b01, 1, TILED)],
        );

        assert_eq!(modifiers_of(WANTED, &told), Some(vec![0, TILED]));
        assert_eq!(modifiers_of(3, &told), Some(vec![0, 5]));
        assert_eq!(modifiers_of(9, &told), None);
    }

    #[test]
    fn a_format_past_the_sixty_fourth_is_found_by_where_its_layout_starts() {
        let mut formats: Vec<u32> = (100..170).collect();

        formats.push(WANTED);

        let told = blob(&formats, &[(u64::MAX, 0, 1), (1 << 6, 64, 2)]);

        assert_eq!(modifiers_of(WANTED, &told), Some(vec![2]));
    }

    #[test]
    fn a_blob_cut_short_anywhere_is_no_answer_and_no_panic() {
        let whole = blob(&[WANTED], &[(1, 0, TILED)]);

        for length in 0..whole.len() {
            assert_eq!(modifiers_of(WANTED, &whole[..length]), None);
        }
    }
}
