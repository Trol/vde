use std::{
    collections::BTreeMap,
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
    process,
    sync::Arc,
};

use vde_color::{FileError, Measured, ProfileFile, icc};
use vde_config::{Screen, profile_in};

use crate::words;

const MOST_STEM_BYTES: usize = 120;
const MOST_SHOWN: usize = 60;
const UNNAMED: &str = "profile";
const OF_A_COPY: &str = ".copy";

#[derive(Clone, PartialEq, Eq)]
pub struct Checked {
    name: String,
    bytes: Arc<Vec<u8>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    NotRead,
    NotAFile,
    TooLarge,
    NotAProfile,
    NotForAScreen,
    OnlyTables,
    Broken,
}

impl std::fmt::Debug for Checked {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Checked")
            .field("name", &self.name)
            .field("length", &self.bytes.len())
            .finish()
    }
}

impl Refused {
    pub fn told(self) -> &'static str {
        match self {
            Self::NotRead => words::screens_profile_not_read(),
            Self::NotAFile => words::screens_profile_not_a_file(),
            Self::TooLarge => words::screens_profile_too_large(),
            Self::NotAProfile => words::screens_profile_not_a_profile(),
            Self::NotForAScreen => words::screens_profile_not_for_a_screen(),
            Self::OnlyTables => words::screens_profile_only_tables(),
            Self::Broken => words::screens_profile_broken(),
        }
    }
}

impl From<FileError> for Refused {
    fn from(error: FileError) -> Self {
        match error {
            FileError::NotRead(_) => Self::NotRead,
            FileError::NotAFile => Self::NotAFile,
            FileError::TooLarge { .. } => Self::TooLarge,
            FileError::NotAProfile(error) => error.into(),
        }
    }
}

impl From<icc::Error> for Refused {
    fn from(error: icc::Error) -> Self {
        match error {
            icc::Error::TooShort | icc::Error::Signature => Self::NotAProfile,

            icc::Error::UnsupportedSpace
            | icc::Error::UnsupportedClass(_)
            | icc::Error::UnsupportedVersion(_) => Self::NotForAScreen,

            icc::Error::MissingTag(_) => Self::OnlyTables,

            icc::Error::ConnectionSpace
            | icc::Error::TooManyTags
            | icc::Error::TagOutOfBounds(_)
            | icc::Error::TagTooLong(_)
            | icc::Error::BadTag(_)
            | icc::Error::MissingWhitePoint
            | icc::Error::InvalidAdaptation
            | icc::Error::ImplausiblePrimaries
            | icc::Error::InvalidCurve
            | icc::Error::CurveNotRepresentable
            | icc::Error::NotMonotone => Self::Broken,
        }
    }
}

pub fn checked(path: &Path) -> Result<Checked, Refused> {
    let bytes = ProfileFile::open(path)?.bytes()?;

    Measured::from_bytes(&bytes)?;

    Ok(Checked {
        name: safe_name(path),
        bytes: Arc::new(bytes),
    })
}

fn safe_name(path: &Path) -> String {
    let part = |part: Option<&std::ffi::OsStr>| {
        part.map(|part| part.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let is_safe = |letter: &char| letter.is_alphanumeric() || " -_.()".contains(*letter);

    let mut stem: String = part(path.file_stem()).chars().filter(is_safe).collect();

    while stem.len() > MOST_STEM_BYTES {
        stem.pop();
    }

    let stem = stem.trim().trim_start_matches('.').trim();
    let stem = if stem.is_empty() { UNNAMED } else { stem };
    let ending = if part(path.extension()).eq_ignore_ascii_case("icm") {
        "icm"
    } else {
        "icc"
    };

    format!("{stem}.{ending}")
}

pub fn kept_in(folder: &Path, profile: &Checked) -> io::Result<String> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;

    let (stem, ending) = profile
        .name
        .rsplit_once('.')
        .unwrap_or((&profile.name, "icc"));
    let mut name = format!("{stem}{OF_A_COPY}.{ending}");
    let mut tried = 1_u32;

    loop {
        let path = folder.join(&name);

        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                written(folder, &name, &profile.bytes)?;
                return Ok(name);
            }

            Err(error) => return Err(error),

            Ok(held) if held.is_file() && held.len() == profile.bytes.len() as u64 => {
                if fs::read(&path)? == *profile.bytes {
                    return Ok(name);
                }
            }

            Ok(_) => {}
        }

        tried += 1;
        name = format!("{stem}-{tried}{OF_A_COPY}.{ending}");
    }
}

fn written(folder: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let beside = folder.join(format!(".{}.new", process::id()));
    let _ = fs::remove_file(&beside);

    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&beside)?;

    let done = file
        .write_all(bytes)
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::rename(&beside, folder.join(name)));

    if done.is_err() {
        let _ = fs::remove_file(&beside);
    }

    done
}

fn copied_from(name: &str) -> Option<String> {
    let (stem, ending) = name.rsplit_once('.')?;

    Some(format!("{}.{ending}", stem.strip_suffix(OF_A_COPY)?))
}

pub fn drop_the_unnamed(
    folder: &Path,
    before: &BTreeMap<String, Screen>,
    named: &[&BTreeMap<String, Screen>],
) {
    let is_named = |name: &str| {
        named
            .iter()
            .flat_map(|screens| screens.values())
            .any(|screen| screen.profile.as_deref() == Some(name))
    };

    for name in before
        .values()
        .filter_map(|screen| screen.profile.as_deref())
        .filter(|name| copied_from(name).is_some() && !is_named(name))
    {
        let Some(path) = profile_in(folder, name) else {
            continue;
        };

        if let Err(error) = fs::remove_file(&path)
            && error.kind() != io::ErrorKind::NotFound
        {
            eprintln!(
                "vde-settings: {} is named by no screen and stays: {error}",
                path.display()
            );
        }
    }
}

pub fn shown(folder: Option<&Path>, name: &str) -> String {
    let description = folder
        .and_then(|folder| profile_in(folder, name))
        .and_then(|path| ProfileFile::open(&path).ok()?.bytes().ok())
        .and_then(|bytes| icc::description(&bytes))
        .map(|description| cleaned(&description))
        .filter(|description| !description.is_empty());

    description.unwrap_or_else(|| cleaned(&copied_from(name).unwrap_or_else(|| name.to_owned())))
}

fn cleaned(text: &str) -> String {
    let turns_the_line = |letter| {
        matches!(
            letter,
            '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
        )
    };
    let kept: String = text
        .chars()
        .filter(|letter| !letter.is_control() && !turns_the_line(*letter))
        .collect();
    let kept = kept.trim();

    if kept.chars().count() <= MOST_SHOWN {
        kept.to_owned()
    } else {
        let cut: String = kept.chars().take(MOST_SHOWN - 1).collect();

        format!("{}…", cut.trim_end())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{
        collections::BTreeMap,
        env,
        fs::{self, File},
        os::unix::fs::PermissionsExt,
        path::{Path, PathBuf},
        process,
        sync::Arc,
    };

    use rustix::fs::{CWD, FileType, Mode, mknodat};
    use vde_color::MOST_PROFILE_BYTES;
    use vde_config::Screen;

    use super::{Checked, MOST_SHOWN, Refused, checked, drop_the_unnamed, kept_in, shown};

    pub(crate) struct Folder(pub PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
            let folder = env::temp_dir().join(format!("vde-settings-{name}-{}", process::id()));

            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn profile(gamma: f64, description: Option<&str>) -> Vec<u8> {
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

        if let Some(description) = description {
            let length = (description.len() as u32 + 1).to_be_bytes();

            tags.push((
                *b"desc",
                [&b"desc\0\0\0\0"[..], &length, description.as_bytes(), b"\0"].concat(),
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

    fn chosen(folder: &Path, name: &str, bytes: &[u8]) -> Checked {
        let path = folder.join(name);

        fs::write(&path, bytes).unwrap();
        checked(&path).unwrap()
    }

    fn naming(profiles: &[&str]) -> BTreeMap<String, Screen> {
        profiles
            .iter()
            .enumerate()
            .map(|(at, profile)| {
                let screen = Screen {
                    profile: Some((*profile).to_owned()),
                    ..Screen::default()
                };

                (format!("DP-{at}"), screen)
            })
            .collect()
    }

    #[test]
    fn a_good_profile_is_copied_for_its_owner_alone() {
        let folder = Folder::new("copied");
        let profiles = folder.0.join("profiles");
        let bytes = profile(2.4, None);

        let name = kept_in(&profiles, &chosen(&folder.0, "panel.icc", &bytes)).unwrap();

        assert_eq!(name, "panel.copy.icc");
        assert_eq!(fs::read(profiles.join(&name)).unwrap(), bytes);

        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;

        assert_eq!(mode(&profiles.join(&name)), 0o600);
        assert_eq!(mode(&profiles), 0o700);
        assert_eq!(fs::read_dir(&profiles).unwrap().count(), 1);
    }

    #[test]
    fn what_cannot_be_used_is_refused_with_its_reason() {
        let folder = Folder::new("refusals");
        let refused = |name: &str| checked(&folder.0.join(name)).unwrap_err();

        fs::write(folder.0.join("words"), "no profile at all".repeat(20)).unwrap();
        fs::write(folder.0.join("dark"), profile(0.0, None)).unwrap();
        fs::write(folder.0.join("short"), "no").unwrap();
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
            .set_len(MOST_PROFILE_BYTES + 1)
            .unwrap();

        assert_eq!(refused("absent"), Refused::NotRead);
        assert_eq!(refused("folder"), Refused::NotAFile);
        assert_eq!(refused("pipe"), Refused::NotAFile);
        assert_eq!(refused("vast"), Refused::TooLarge);
        assert_eq!(refused("words"), Refused::NotAProfile);
        assert_eq!(refused("short"), Refused::NotAProfile);
        assert_eq!(refused("dark"), Refused::Broken);
    }

    #[test]
    fn an_odd_name_is_made_a_plain_safe_one() {
        let folder = Folder::new("names");
        let bytes = profile(2.4, None);

        for (given, kept) in [
            ("My screen (D65).ICM", "My screen (D65).icm"),
            (".hidden.icc", "hidden.icc"),
            ("a;b$c\n'd.icc", "abcd.icc"),
            ("Ekran główny.profile", "Ekran główny.icc"),
            ("***", "profile.icc"),
            ("...", "profile.icc"),
        ] {
            let found = chosen(&folder.0, given, &bytes);

            assert_eq!(found.name, kept, "{given:?}");
        }

        let long = chosen(&folder.0, &format!("{}.icc", "ż".repeat(100)), &bytes);

        assert!(long.name.len() <= 124, "{}", long.name.len());
        assert_eq!(
            chosen(&folder.0, "x.icc", &bytes).name,
            "x.icc",
            "the path is left behind"
        );
    }

    #[test]
    fn the_same_name_twice_never_writes_over_another() {
        let folder = Folder::new("twice");
        let profiles = folder.0.join("profiles");
        let (first, second) = (profile(2.4, None), profile(2.2, None));

        let kept =
            |bytes: &[u8]| kept_in(&profiles, &chosen(&folder.0, "panel.icc", bytes)).unwrap();

        assert_eq!(kept(&first), "panel.copy.icc");
        assert_eq!(kept(&second), "panel-2.copy.icc");
        assert_eq!(kept(&first), "panel.copy.icc");
        assert_eq!(kept(&second), "panel-2.copy.icc");
        assert_eq!(fs::read(profiles.join("panel.copy.icc")).unwrap(), first);
        assert_eq!(fs::read(profiles.join("panel-2.copy.icc")).unwrap(), second);

        fs::create_dir(profiles.join("panel-3.copy.icc")).unwrap();

        assert_eq!(kept(&profile(2.6, None)), "panel-4.copy.icc");
    }

    #[test]
    fn a_copy_goes_once_no_screen_names_it_and_stays_while_one_does() {
        let folder = Folder::new("unused");
        let there = |name: &str| folder.0.join(name).exists();

        for name in [
            "shared.copy.icc",
            "alone.copy.icc",
            "held.copy.icc",
            "unasked.copy.icc",
            "by-hand.icc",
        ] {
            fs::write(folder.0.join(name), "x").unwrap();
        }

        let before = naming(&[
            "shared.copy.icc",
            "shared.copy.icc",
            "alone.copy.icc",
            "held.copy.icc",
            "by-hand.icc",
        ]);
        let after = naming(&["shared.copy.icc"]);
        let held = naming(&["held.copy.icc"]);

        drop_the_unnamed(&folder.0, &before, &[&after, &held]);

        assert!(there("shared.copy.icc"));
        assert!(!there("alone.copy.icc"));
        assert!(there("held.copy.icc"));
        assert!(there("unasked.copy.icc"));
        assert!(there("by-hand.icc"));

        drop_the_unnamed(
            &folder.0.join("inner"),
            &naming(&["../shared.copy.icc"]),
            &[&BTreeMap::new()],
        );

        assert!(there("shared.copy.icc"));
    }

    #[test]
    fn a_profile_is_called_by_what_it_says_or_else_by_its_file() {
        let folder = Folder::new("shown");
        let said = |name: &str, description: Option<&str>| {
            fs::write(folder.0.join(name), profile(2.2, description)).unwrap();
            shown(Some(&folder.0), name)
        };

        assert_eq!(said("a.icc", Some("Studio panel")), "Studio panel");
        assert_eq!(said("b.icc", None), "b.icc");
        assert_eq!(said("c.icc", Some(" \u{202e}\u{7}\n ")), "c.icc");
        assert_eq!(said("d.icc", Some("Pa\u{1b}nel\n\u{202e}one")), "Panelone");

        let long = said("e.icc", Some(&"long ".repeat(40)));

        assert!(long.chars().count() <= MOST_SHOWN, "{long}");
        assert!(long.ends_with('…'), "{long}");
        assert_eq!(shown(Some(&folder.0), "gone.icc"), "gone.icc");
        assert_eq!(shown(None, "a\u{7}.icc"), "a.icc");
        assert_eq!(shown(None, "panel-2.copy.icc"), "panel-2.icc");
    }

    #[test]
    fn what_was_checked_is_what_is_kept_even_if_the_file_changes_after() {
        let folder = Folder::new("after");
        let found = chosen(&folder.0, "panel.icc", &profile(2.4, None));

        fs::write(folder.0.join("panel.icc"), "something else").unwrap();

        assert_eq!(found.bytes, Arc::new(profile(2.4, None)));
    }
}
