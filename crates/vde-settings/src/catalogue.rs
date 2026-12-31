use std::collections::HashMap;

pub const CONTEXT: char = '\u{4}';

pub fn messages(bytes: &[u8]) -> HashMap<&str, &str> {
    read(bytes).unwrap_or_default().into_iter().collect()
}

fn read(bytes: &[u8]) -> Option<Vec<(&str, &str)>> {
    const LITTLE: [u8; 4] = [0xde, 0x12, 0x04, 0x95];
    const BIG: [u8; 4] = [0x95, 0x04, 0x12, 0xde];
    const ENTRY: usize = 8;

    let magic: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
    let is_little = match magic {
        LITTLE => true,
        BIG => false,
        _ => return None,
    };
    let number = |at: usize| {
        let four: [u8; 4] = bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
        let number = if is_little {
            u32::from_le_bytes(four)
        } else {
            u32::from_be_bytes(four)
        };

        usize::try_from(number).ok()
    };
    let text = |table: usize, place: usize| {
        let entry = table.checked_add(place.checked_mul(ENTRY)?)?;
        let (length, from) = (number(entry)?, number(entry.checked_add(4)?)?);

        let all = std::str::from_utf8(bytes.get(from..from.checked_add(length)?)?).ok()?;

        all.split('\0').next()
    };
    let (count, originals, translations) = (number(8)?, number(12)?, number(16)?);

    (0..count.min(bytes.len() / ENTRY))
        .map(|place| Some((text(originals, place)?, text(translations, place)?)))
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::messages;

    pub(crate) fn compiled(all: &[(&str, &str)]) -> Vec<u8> {
        const HEAD: usize = 28;

        let count = all.len();
        let originals = HEAD;

        let translations = originals + count * 8;
        let mut tables = [Vec::new(), Vec::new()];
        let mut strings = Vec::new();
        let strings_from = translations + count * 8;

        for (table, texts) in tables.iter_mut().zip([
            all.iter().map(|(from, _)| *from).collect::<Vec<_>>(),
            all.iter().map(|(_, to)| *to).collect(),
        ]) {
            for text in texts {
                table.extend((text.len() as u32).to_le_bytes());
                table.extend(((strings_from + strings.len()) as u32).to_le_bytes());
                strings.extend(text.as_bytes());
                strings.push(0);
            }
        }

        let head = [
            0x9504_12de,
            0,
            count as u32,
            originals as u32,
            translations as u32,
            0,
            0,
        ];

        head.into_iter()
            .flat_map(u32::to_le_bytes)
            .chain(tables.concat())
            .chain(strings)
            .collect()
    }

    #[test]
    fn what_a_catalogue_of_the_system_says_is_read() {
        let bytes = compiled(&[
            ("Poland", "Polen"),
            ("City in Poland\u{4}Warsaw", "Warschau"),
        ]);
        let read = messages(&bytes);

        assert_eq!(read.get("Poland"), Some(&"Polen"));
        assert_eq!(read.get("City in Poland\u{4}Warsaw"), Some(&"Warschau"));
    }

    #[test]
    fn a_catalogue_that_is_cut_off_or_is_none_says_nothing() {
        let bytes = compiled(&[("Poland", "Polen")]);

        for broken in [
            &bytes[..3],
            &bytes[..30],
            &bytes[..bytes.len() - 4],
            b"not a catalogue at all",
        ] {
            assert!(messages(broken).is_empty());
        }
    }
}
