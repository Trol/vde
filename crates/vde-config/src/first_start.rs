use std::{io, path::Path};

use crate::{
    settings::place,
    written::{replaced, state_file},
};

const WAS_SHOWN: &str = "vde/first-start";

pub struct FirstStart;

impl FirstStart {
    pub fn is_due() -> bool {
        let Ok(settings) = place() else {
            return false;
        };

        state_file(WAS_SHOWN).is_some_and(|shown| is_due_at(&settings, &shown))
    }

    pub fn is_shown() -> io::Result<()> {
        state_file(WAS_SHOWN).map_or(Ok(()), |shown| replaced(&shown, ""))
    }
}

fn is_due_at(settings: &Path, shown: &Path) -> bool {
    let is_missing = |path: &Path| matches!(path.try_exists(), Ok(false));

    is_missing(settings) && is_missing(shown)
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use super::is_due_at;
    use crate::written::replaced;

    #[test]
    fn it_is_due_once_and_only_for_somebody_without_settings() {
        let folder = env::temp_dir().join(format!("vde-first-start-{}", process::id()));
        let (settings, shown) = (folder.join("settings.toml"), folder.join("state/shown"));

        assert!(is_due_at(&settings, &shown));

        replaced(&shown, "").unwrap();

        assert!(!is_due_at(&settings, &shown));

        fs::remove_file(&shown).unwrap();
        fs::write(&settings, "").unwrap();

        assert!(!is_due_at(&settings, &shown));

        fs::remove_dir_all(folder).unwrap();
    }
}
