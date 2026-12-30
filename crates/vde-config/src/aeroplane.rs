use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::written::{replaced, state_file};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Aeroplane {
    pub wifi: bool,
    pub bluetooth: bool,
    pub broadband: bool,
}

impl Aeroplane {
    pub fn place() -> Option<PathBuf> {
        const FILE: &str = "vde/aeroplane";

        state_file(FILE)
    }

    pub fn load_from(path: &Path) -> Option<Self> {
        let text = fs::read_to_string(path).ok()?;
        let was_on = |radio| text.lines().any(|line| line.trim() == radio);

        Some(Self {
            wifi: was_on("wifi"),
            bluetooth: was_on("bluetooth"),
            broadband: was_on("broadband"),
        })
    }

    pub fn keep_at(path: &Path, aeroplane: Option<Self>) -> io::Result<()> {
        let Some(aeroplane) = aeroplane else {
            return match fs::remove_file(path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        };
        let radios = [
            ("wifi", aeroplane.wifi),
            ("bluetooth", aeroplane.bluetooth),
            ("broadband", aeroplane.broadband),
        ];
        let text: String = radios
            .into_iter()
            .filter(|(_, was_on)| *was_on)
            .map(|(radio, _)| format!("{radio}\n"))
            .collect();

        replaced(path, &text)
    }
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use super::Aeroplane;

    #[test]
    fn which_radios_were_on_is_remembered_until_aeroplane_mode_is_left() {
        let folder = env::temp_dir().join(format!("vde-aeroplane-{}", process::id()));
        let path = folder.join("vde/aeroplane");
        let before = Aeroplane {
            wifi: true,
            bluetooth: false,
            broadband: true,
        };

        assert_eq!(Aeroplane::load_from(&path), None);

        Aeroplane::keep_at(&path, Some(before)).unwrap();

        assert_eq!(Aeroplane::load_from(&path), Some(before));

        Aeroplane::keep_at(&path, Some(Aeroplane::default())).unwrap();

        assert_eq!(Aeroplane::load_from(&path), Some(Aeroplane::default()));

        Aeroplane::keep_at(&path, None).unwrap();
        Aeroplane::keep_at(&path, None).unwrap();

        assert_eq!(Aeroplane::load_from(&path), None);

        fs::remove_dir_all(&folder).unwrap();
    }
}
