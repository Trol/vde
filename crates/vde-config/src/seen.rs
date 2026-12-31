use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::written::{replaced, state_file};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeenIcon {
    pub id: String,
    pub name: String,
}

impl SeenIcon {
    pub fn place() -> Option<PathBuf> {
        const FILE: &str = "vde/taskbar-icons/seen";

        state_file(FILE)
    }

    pub fn picture_beside(list: &Path, id: &str) -> PathBuf {
        const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
        const PRIME: u64 = 0x0100_0000_01b3;

        let named = id.bytes().fold(OFFSET, |named, byte| {
            (named ^ u64::from(byte)).wrapping_mul(PRIME)
        });

        list.with_file_name(format!("{named:016x}.png"))
    }

    pub fn load_from(list: &Path) -> Vec<Self> {
        let text = fs::read_to_string(list).unwrap_or_default();

        text.lines()
            .filter_map(|line| line.split_once('\t'))
            .map(|(id, name)| Self {
                id: id.to_owned(),
                name: name.to_owned(),
            })
            .collect()
    }

    pub fn remember_at(list: &Path, here: &[Self]) -> io::Result<()> {
        const MOST: usize = 64;

        let mut all = Self::load_from(list);

        for seen in here {
            let kept = Self {
                id: on_one_line(&seen.id),
                name: on_one_line(&seen.name),
            };

            match all.iter_mut().find(|known| known.id == kept.id) {
                Some(known) => *known = kept,
                None => all.push(kept),
            }
        }

        let forgotten = all.len().saturating_sub(MOST);

        for gone in all.drain(..forgotten) {
            match fs::remove_file(Self::picture_beside(list, &gone.id)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }

        let text: String = all
            .iter()
            .map(|seen| format!("{}\t{}\n", seen.id, seen.name))
            .collect();

        replaced(list, &text)
    }
}

fn on_one_line(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use super::SeenIcon;

    #[test]
    fn a_program_is_remembered_with_its_newest_name_while_it_is_not_running() {
        let folder = env::temp_dir().join(format!("vde-seen-{}", process::id()));
        let list = folder.join("vde/taskbar-icons/seen");
        let seen = |id: &str, name: &str| SeenIcon {
            id: id.to_owned(),
            name: name.to_owned(),
        };

        assert!(SeenIcon::load_from(&list).is_empty());

        SeenIcon::remember_at(&list, &[seen("chat", "Parley"), seen("sync", "Cloud")]).unwrap();
        SeenIcon::remember_at(&list, &[seen("chat", "Parley\n2 new\tmessages")]).unwrap();

        assert_eq!(
            SeenIcon::load_from(&list),
            [seen("chat", "Parley 2 new messages"), seen("sync", "Cloud")]
        );

        let many: Vec<SeenIcon> = (0..70)
            .map(|place| seen(&place.to_string(), "one"))
            .collect();

        SeenIcon::remember_at(&list, &many).unwrap();

        let kept = SeenIcon::load_from(&list);

        assert_eq!(kept.len(), 64);
        assert_eq!(kept.last(), many.last());
        assert_ne!(
            SeenIcon::picture_beside(&list, "chat"),
            SeenIcon::picture_beside(&list, "sync")
        );

        fs::remove_dir_all(&folder).unwrap();
    }
}
