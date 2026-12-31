use std::{
    collections::BTreeMap,
    fs::File,
    io,
    os::unix::fs::FileExt,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustix::fs::{FileType, Mode, OFlags, fstat, open};
use vde_color::{
    Measured,
    icc::{self, ReadError},
};
use vde_config::{Screen as Wished, profile_in, profiles_folder};

const MOST_BYTES: u64 = 32 << 20;

#[derive(Debug, thiserror::Error)]
enum Unusable {
    #[error("there is no folder of profiles without a home")]
    NoFolder,
    #[error("a profile is named by the name of its file without any path")]
    NotAName,
    #[error("the profile cannot be read")]
    NotRead(#[source] io::Error),
    #[error("the profile is no regular file")]
    NotAFile,
    #[error("the profile has {length} bytes, more than {MOST_BYTES}")]
    TooLarge { length: u64 },
    #[error(transparent)]
    NotAProfile(icc::Error),
}

pub struct Profiles {
    folder: Option<PathBuf>,
    told: BTreeMap<String, String>,
}

impl Profiles {
    pub fn of_the_person() -> Self {
        Self::over(profiles_folder().ok())
    }

    pub const fn over(folder: Option<PathBuf>) -> Self {
        Self {
            folder,
            told: BTreeMap::new(),
        }
    }

    pub fn measured(
        &mut self,
        screens: &BTreeMap<String, Wished>,
    ) -> BTreeMap<String, Arc<Measured>> {
        let asked: Vec<(&String, &String)> = screens
            .iter()
            .filter(|(_, wished)| wished.is_corrected)
            .filter_map(|(screen, wished)| Some((screen, wished.profile.as_ref()?)))
            .collect();

        self.told
            .retain(|told, _| asked.iter().any(|(screen, _)| *screen == told));

        let mut measured = BTreeMap::new();

        for (screen, profile) in asked {
            match read(self.folder.as_deref(), profile) {
                Ok(found) => {
                    self.told.remove(screen);
                    measured.insert(screen.clone(), Arc::new(found));
                }

                Err(error) => self.tell(screen, profile, &error),
            }
        }

        measured
    }

    fn tell(&mut self, screen: &str, profile: &str, error: &Unusable) {
        let why = format!("{profile}: {error:?}");

        if self.told.get(screen) == Some(&why) {
            return;
        }

        tracing::warn!(
            screen,
            profile,
            error = error as &dyn std::error::Error,
            "the screen goes by its EDID instead of its profile"
        );
        self.told.insert(screen.to_owned(), why);
    }
}

fn read(folder: Option<&Path>, name: &str) -> Result<Measured, Unusable> {
    let folder = folder.ok_or(Unusable::NoFolder)?;
    let path = profile_in(folder, name).ok_or(Unusable::NotAName)?;
    let not_read = |errno: rustix::io::Errno| Unusable::NotRead(errno.into());

    let file = open(
        &path,
        OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map(File::from)
    .map_err(not_read)?;
    let held = fstat(&file).map_err(not_read)?;

    if FileType::from_raw_mode(held.st_mode) != FileType::RegularFile {
        return Err(Unusable::NotAFile);
    }

    let length = held.st_size.unsigned_abs();

    if length > MOST_BYTES {
        return Err(Unusable::TooLarge { length });
    }

    Measured::read_from(length, |at, into| file.read_exact_at(into, at)).map_err(
        |error| match error {
            ReadError::Io(source) => Unusable::NotRead(source),
            ReadError::Profile(source) => Unusable::NotAProfile(source),
        },
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{
        collections::BTreeMap,
        env,
        fs::{self, File},
        path::PathBuf,
        process,
    };

    use rustix::fs::{CWD, FileType, Mode, mknodat};
    use vde_color::{Display, icc};
    use vde_config::Screen as Wished;

    use super::{MOST_BYTES, Profiles, Unusable, read};

    pub(crate) struct Folder(pub PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
            let folder = env::temp_dir().join(format!("vde-profiles-{name}-{}", process::id()));

            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn profile(gamma: f64, calibration: Option<f64>) -> Vec<u8> {
        const COLORANTS: [[f64; 3]; 3] = [
            [0.515_12, 0.241_20, -0.001_05],
            [0.291_98, 0.692_25, 0.041_89],
            [0.157_10, 0.066_57, 0.784_07],
        ];
        const WHITE: [f64; 3] = [0.950_46, 1.0, 1.089_06];

        let numbers = |values: &[f64]| -> Vec<u8> {
            values
                .iter()
                .flat_map(|value| ((value * 65_536.0).round() as i32).to_be_bytes())
                .collect()
        };
        let xyz = |values: [f64; 3]| [&b"XYZ \0\0\0\0"[..], &numbers(&values)].concat();
        let curve = [&b"para\0\0\0\0\0\0\0\0"[..], &numbers(&[gamma])].concat();
        let [red, green, blue] = COLORANTS;

        let mut tags = vec![
            (*b"rXYZ", xyz(red)),
            (*b"gXYZ", xyz(green)),
            (*b"bXYZ", xyz(blue)),
            (*b"wtpt", xyz(WHITE)),
            (*b"rTRC", curve.clone()),
            (*b"gTRC", curve.clone()),
            (*b"bTRC", curve),
        ];

        if let Some(most) = calibration {
            let formula = [[1.0, 0.0, most]; 3].concat();

            tags.push((
                *b"vcgt",
                [&b"vcgt\0\0\0\0\0\0\0\x01"[..], &numbers(&formula)].concat(),
            ));
        }

        let mut header = vec![0; 128];

        header[8] = 4;
        header[12..24].copy_from_slice(b"mntrRGB XYZ ");
        header[36..40].copy_from_slice(b"acsp");

        let mut table = (tags.len() as u32).to_be_bytes().to_vec();
        let mut data = Vec::new();
        let data_at = 128 + 4 + tags.len() * 12;

        for (name, value) in &tags {
            table.extend(name);
            table.extend(((data_at + data.len()) as u32).to_be_bytes());
            table.extend((value.len() as u32).to_be_bytes());
            data.extend(value);
        }

        [header, table, data].concat()
    }

    fn asking(profile: &str) -> BTreeMap<String, Wished> {
        let wished = Wished {
            profile: Some(profile.to_owned()),
            ..Wished::default()
        };

        BTreeMap::from([("DP-1".to_owned(), wished)])
    }

    #[test]
    fn a_profile_in_the_folder_is_read_for_the_screen_that_names_it() {
        let folder = Folder::new("read");

        fs::write(folder.0.join("panel.icc"), profile(2.4, Some(0.8))).unwrap();

        let measured = Profiles::over(Some(folder.0.clone())).measured(&asking("panel.icc"));

        assert_ne!(measured["DP-1"].display, Display::SRGB);
        assert!(measured["DP-1"].calibration.is_some());
    }

    #[test]
    fn a_screen_that_is_not_corrected_or_names_no_profile_has_none_read() {
        let folder = Folder::new("unasked");

        fs::write(folder.0.join("panel.icc"), profile(2.4, None)).unwrap();

        let mut screens = asking("panel.icc");

        screens.get_mut("DP-1").unwrap().is_corrected = false;
        screens.insert("DP-2".to_owned(), Wished::default());

        let mut profiles = Profiles::over(Some(folder.0.clone()));

        assert!(profiles.measured(&screens).is_empty());
        assert!(profiles.told.is_empty());
    }

    #[test]
    fn what_cannot_be_taken_says_why() {
        let folder = Folder::new("refused");
        let found = |name: &str| read(Some(&folder.0), name);

        fs::write(folder.0.join("words"), "no profile at all").unwrap();
        fs::create_dir(folder.0.join("folder")).unwrap();
        mknodat(
            CWD,
            folder.0.join("pipe"),
            FileType::Fifo,
            Mode::from_raw_mode(0o600),
            0,
        )
        .unwrap();
        File::create(folder.0.join("vast"))
            .unwrap()
            .set_len(MOST_BYTES + 1)
            .unwrap();

        assert!(matches!(found("../words"), Err(Unusable::NotAName)));
        assert!(matches!(found("/etc/passwd"), Err(Unusable::NotAName)));
        assert!(matches!(found("absent"), Err(Unusable::NotRead(_))));
        assert!(matches!(found("folder"), Err(Unusable::NotAFile)));
        assert!(matches!(found("pipe"), Err(Unusable::NotAFile)));
        assert!(matches!(found("vast"), Err(Unusable::TooLarge { .. })));
        assert!(matches!(
            found("words"),
            Err(Unusable::NotAProfile(icc::Error::TooShort))
        ));
        assert!(matches!(read(None, "words"), Err(Unusable::NoFolder)));
    }

    #[test]
    fn what_is_wrong_with_a_profile_is_said_once_until_it_is_otherwise() {
        let folder = Folder::new("once");
        let mut profiles = Profiles::over(Some(folder.0.clone()));
        let screens = asking("panel.icc");

        assert!(profiles.measured(&screens).is_empty());

        let absent = profiles.told["DP-1"].clone();

        assert!(profiles.measured(&screens).is_empty());
        assert_eq!(profiles.told["DP-1"], absent);

        fs::write(folder.0.join("panel.icc"), "no profile at all").unwrap();

        assert!(profiles.measured(&screens).is_empty());
        assert_ne!(profiles.told["DP-1"], absent);

        fs::write(folder.0.join("panel.icc"), profile(2.2, None)).unwrap();

        assert_eq!(profiles.measured(&screens).len(), 1);
        assert!(profiles.told.is_empty());
    }
}
