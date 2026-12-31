use std::{
    env,
    ffi::OsStr,
    fs::{self, OpenOptions, Permissions},
    io::{self, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
};

use jiff::{Timestamp, ZonedDateTime};
use vde_core::Picture;
use vde_dates::Dates;
use vde_programs::{Dress, Mimes, Shelf};
use vde_toolkit::{config::Settings, theme::Appearance};
use vde_work::saved;

use crate::{
    remembered::{Unremembered, state_file},
    words,
};

const MOST_FILES: usize = 10;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recent {
    files: Vec<(i64, PathBuf)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lately {
    pub path: PathBuf,
    pub name: String,
    pub folder: String,
    pub when: String,
    pub picture: Option<Picture>,
}

impl Recent {
    pub fn place() -> Option<PathBuf> {
        state_file("vde/recent-texts")
    }

    pub fn load_from(place: &Path) -> Self {
        let written = fs::read(place).unwrap_or_default();
        let files = written
            .split(|byte| *byte == b'\n')
            .filter_map(|line| {
                let tab = line.iter().position(|byte| *byte == b'\t')?;
                let at = str::from_utf8(&line[..tab]).ok()?.parse().ok()?;
                let path = PathBuf::from(OsStr::from_bytes(&line[tab + 1..]));

                path.is_absolute().then_some((at, path))
            })
            .take(MOST_FILES)
            .collect();

        Self { files }
    }

    pub fn add(&mut self, path: &Path, at: i64) {
        if path.as_os_str().as_bytes().contains(&b'\n') {
            return;
        }

        self.files.retain(|(_, known)| known != path);
        self.files.insert(0, (at, path.to_path_buf()));
        self.files.truncate(MOST_FILES);
    }

    pub fn still_there(&self) -> impl Iterator<Item = (i64, &Path)> {
        self.files
            .iter()
            .filter(|(_, path)| path.is_file())
            .map(|(at, path)| (*at, path.as_path()))
    }

    pub fn save_to(&self, place: &Path) -> Result<(), Unremembered> {
        if let Some(folder) = place.parent() {
            fs::create_dir_all(folder).map_err(|source| Unremembered::Folder {
                folder: folder.to_path_buf(),
                source,
            })?;
        }

        kept_to_oneself(place).map_err(|source| Unremembered::Private {
            file: place.to_path_buf(),
            source,
        })?;
        saved(place, None, |into: &mut dyn Write| {
            for (at, path) in &self.files {
                write!(into, "{at}\t")?;
                into.write_all(path.as_os_str().as_bytes())?;
                into.write_all(b"\n")?;
            }

            Ok(())
        })?;
        Ok(())
    }
}

pub fn lately(place: &Path) -> Vec<Lately> {
    const SIDE: u32 = 48;

    let settings = Settings::load().unwrap_or_default();
    let dates = Dates::of_the_person(settings.time.hours);
    let now = ZonedDateTime::now();
    let home = env::home_dir();
    let recent = Recent::load_from(place);
    let files: Vec<(i64, &Path)> = recent.still_there().collect();

    let pictures = pictures_of(files.iter().map(|(_, path)| *path), SIDE, &settings);

    files
        .into_iter()
        .zip(pictures)
        .map(|((at, path), picture)| Lately {
            path: path.to_path_buf(),
            name: path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned(),
            folder: folder_told(path, home.as_deref()),
            when: when(at, &now, &dates),
            picture,
        })
        .collect()
}

pub fn pictures_of<'a>(
    paths: impl Iterator<Item = &'a Path>,
    side: u32,
    settings: &Settings,
) -> Vec<Option<Picture>> {
    let mimes = Mimes::load();
    let dress = Dress {
        theme: settings.icons.theme.clone(),
        folders: None,
        is_on_dark: settings.appearance == Appearance::Dark,
        accent: Some(settings.accent_on_dark()),
    };
    let mut shelf = Shelf::default();

    let icons = shelf.icons(&dress);

    paths
        .map(|path| {
            mimes
                .icons_of(&mimes.of_a_file(path))
                .iter()
                .find_map(|name| icons.drawn(name, side))
        })
        .collect()
}

fn kept_to_oneself(place: &Path) -> io::Result<()> {
    const ONLY_THE_OWNER: u32 = 0o600;

    let file = OpenOptions::new()
        .append(true)
        .create(true)
        .mode(ONLY_THE_OWNER)
        .open(place)?;

    file.set_permissions(Permissions::from_mode(ONLY_THE_OWNER))
}

fn folder_told(path: &Path, home: Option<&Path>) -> String {
    let folder = path.parent().unwrap_or(path);

    match home.and_then(|home| folder.strip_prefix(home).ok()) {
        Some(below) if below.as_os_str().is_empty() => "~".to_owned(),
        Some(below) => format!("~/{}", below.display()),
        None => folder.display().to_string(),
    }
}

fn when(second: i64, now: &ZonedDateTime, dates: &Dates) -> String {
    let Ok(then) = Timestamp::from_second(second) else {
        return String::new();
    };
    let then = then.to_zoned_datetime(now.time_zone().clone());
    let day = then.date();

    if day == now.date() {
        words::today_at(dates.time(then.time()))
    } else if Some(day) == now.date().yesterday().ok() {
        words::yesterday_at(dates.time(then.time()))
    } else if day.year() == now.year() {
        dates.day_in_short(day)
    } else {
        dates.date_in_short(day)
    }
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        os::unix::fs::PermissionsExt,
        path::{Path, PathBuf},
        process,
    };

    use jiff::{civil::date, tz::TimeZone};
    use vde_dates::Dates;

    use super::{MOST_FILES, Recent, folder_told, when};

    fn folder(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("vde-editor-recent-{name}-{}", process::id()));

        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn there(recent: &Recent) -> Vec<String> {
        recent
            .still_there()
            .map(|(_, path)| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn the_latest_opened_comes_first_ten_are_kept_and_nobody_else_may_read_them() {
        let folder = folder("kept");
        let place = folder.join("vde/recent-texts");
        let file = |number: usize| folder.join(format!("{number}"));
        let mut recent = Recent::load_from(&place);

        for number in 0..MOST_FILES + 2 {
            fs::write(file(number), "").unwrap();
            recent.add(&file(number), number as i64);
        }

        recent.add(&file(5), 100);
        recent.add(&folder.join("a\nb"), 101);
        recent.save_to(&place).unwrap();

        let loaded = Recent::load_from(&place);

        assert_eq!(loaded, recent);
        assert_eq!(
            there(&loaded),
            ["5", "11", "10", "9", "8", "7", "6", "4", "3", "2"]
        );
        assert_eq!(
            fs::metadata(&place).unwrap().permissions().mode() & 0o777,
            0o600
        );

        fs::set_permissions(&place, fs::Permissions::from_mode(0o644)).unwrap();
        loaded.save_to(&place).unwrap();

        assert_eq!(
            fs::metadata(&place).unwrap().permissions().mode() & 0o777,
            0o600
        );

        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_file_that_is_gone_is_left_out() {
        let folder = folder("gone");
        let mut recent = Recent::default();

        for name in ["stays", "goes"] {
            fs::write(folder.join(name), "").unwrap();
            recent.add(&folder.join(name), 0);
        }

        fs::remove_file(folder.join("goes")).unwrap();

        assert_eq!(there(&recent), ["stays"]);

        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_folder_is_told_from_home_and_a_time_by_how_long_ago_it_was() {
        let home = Path::new("/h");
        let now = date(2026, 12, 30)
            .at(15, 0, 0, 0)
            .to_zoned_datetime(TimeZone::UTC)
            .unwrap();
        let dates = Dates::default();

        let told = |year, month, day| {
            let then = date(year, month, day)
                .at(14, 20, 0, 0)
                .to_zoned_datetime(TimeZone::UTC)
                .unwrap();

            when(then.timestamp().as_second(), &now, &dates)
        };

        assert_eq!(folder_told(Path::new("/h/a/b.rs"), Some(home)), "~/a");
        assert_eq!(folder_told(Path::new("/h/b.rs"), Some(home)), "~");
        assert_eq!(folder_told(Path::new("/etc/hosts"), Some(home)), "/etc");
        assert_eq!(told(2026, 12, 30), "Today, 14:20");
        assert_eq!(told(2026, 12, 29), "Yesterday, 14:20");
        assert_eq!(told(2026, 12, 28), "Mon 28 Dec");
        assert_eq!(told(2025, 12, 28), dates.date_in_short(date(2025, 12, 28)));
    }
}
