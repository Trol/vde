use std::{collections::BTreeSet, env, fs, path::Path};

const FOLDER: &str = "/usr/lib/locale";

pub fn locales() -> Vec<String> {
    let archive = env::var_os("LOCALE_ARCHIVE").map_or_else(
        || Path::new(FOLDER).join("locale-archive"),
        std::path::PathBuf::from,
    );
    let archived = fs::read(archive)
        .map(|archive| names_in(&archive))
        .unwrap_or_default();
    let apart = fs::read_dir(FOLDER)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok());

    in_utf8(archived.into_iter().chain(apart))
}

fn in_utf8(names: impl Iterator<Item = String>) -> Vec<String> {
    let kept: BTreeSet<String> = names
        .filter_map(|name| {
            let (place, rest) = name.split_once('.')?;
            let (codeset, variant) = rest.split_at(rest.find('@').unwrap_or(rest.len()));
            let is_utf8 = codeset.replace('-', "").eq_ignore_ascii_case("utf8");

            (is_utf8 && place != "C").then(|| format!("{place}.UTF-8{variant}"))
        })
        .collect();

    kept.into_iter().collect()
}

fn names_in(archive: &[u8]) -> Vec<String> {
    const MAGIC: u32 = 0xde02_0109;
    const TABLE_AT: usize = 8;
    const TABLE_SIZE: usize = 16;
    const ENTRY: usize = 12;

    let number = |at: usize| {
        let four: [u8; 4] = archive.get(at..at.checked_add(4)?)?.try_into().ok()?;

        Some(u32::from_ne_bytes(four))
    };
    let place = |at: usize| usize::try_from(number(at)?).ok();
    let name = |at: usize| {
        let from = archive.get(at..)?;
        let length = from.iter().position(|byte| *byte == 0)?;

        String::from_utf8(from[..length].to_vec()).ok()
    };

    if number(0) != Some(MAGIC) {
        return Vec::new();
    }

    let (Some(table), Some(size)) = (place(TABLE_AT), place(TABLE_SIZE)) else {
        return Vec::new();
    };

    (0..size.min(archive.len() / ENTRY))
        .filter_map(|entry| {
            let at = table.checked_add(entry * ENTRY)?;
            let (name_at, record_at) = (place(at + 4)?, place(at + 8)?);

            (record_at != 0).then(|| name(name_at))?
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{in_utf8, names_in};

    fn archive(entries: &[(&str, u32)]) -> Vec<u8> {
        const HEAD: usize = 20;

        let strings_from = HEAD + entries.len() * 12;
        let mut table = Vec::new();
        let mut strings = Vec::new();

        for (name, record) in entries {
            let name_at = (strings_from + strings.len()) as u32;

            for number in [0, name_at, *record] {
                table.extend(u32::to_ne_bytes(number));
            }

            strings.extend(name.as_bytes());
            strings.push(0);
        }

        [0xde02_0109, 1, HEAD as u32, 0, entries.len() as u32]
            .into_iter()
            .flat_map(u32::to_ne_bytes)
            .chain(table)
            .chain(strings)
            .collect()
    }

    #[test]
    fn the_archive_of_the_system_names_what_is_installed() {
        let archive = archive(&[("de_DE.utf8", 1), ("gone_ZZ.utf8", 0), ("it_IT", 1)]);

        assert_eq!(names_in(&archive), ["de_DE.utf8", "it_IT"]);
        assert!(names_in(&archive[..30]).is_empty());
        assert!(names_in(b"not an archive, long enough to have a head").is_empty());
    }

    #[test]
    fn only_what_writes_in_utf_8_is_offered_and_once() {
        let names = [
            "pl_PL.utf8",
            "pl_PL.UTF-8",
            "ca_ES.utf8@valencia",
            "de_DE.iso88591",
            "de_DE",
            "C.utf8",
        ];

        assert_eq!(
            in_utf8(names.into_iter().map(str::to_owned)),
            ["ca_ES.UTF-8@valencia", "pl_PL.UTF-8"]
        );
    }
}
