use std::{
    fs, io,
    path::{Path, PathBuf},
};

use vde_config::Settings;
use vde_core::path_of;
use vde_work::Leave;

use crate::{files::free_name, leave, programs::Asked};

#[derive(Debug, thiserror::Error)]
pub enum Unhung {
    #[error("{address} is no file")]
    NoFile { address: String },
    #[error("nowhere is a place to keep it")]
    NoHome,
    #[error("the picture could not be asked about or kept")]
    NotKept {
        #[from]
        source: io::Error,
    },
    #[error(transparent)]
    Settings(#[from] vde_config::Error),
}

pub fn hung(program: &str, address: &str, asked: &Asked) -> Result<bool, Unhung> {
    let picture = path_of(address).ok_or_else(|| Unhung::NoFile {
        address: address.to_owned(),
    })?;
    let wish = Leave {
        title: "Use this picture as the wallpaper?".to_owned(),
        about: if program.is_empty() {
            "A program would like to change it.".to_owned()
        } else {
            format!("{program} would like to change it.")
        },
        picture: Some(picture.clone()),
        grants: "Use it".to_owned(),
        ..Leave::default()
    };

    if leave::given(&wish, asked)?.is_none() {
        return Ok(false);
    }

    let folder = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(std::env::home_dir()?.join(".local/share")))
        .ok_or(Unhung::NoHome)?
        .join("vde/wallpaper-from-programs");
    let kept = kept_in(&folder, &picture)?;
    let mut settings = Settings::load()?;

    settings.wallpaper.picture = Some(kept);
    settings.save()?;
    Ok(true)
}

fn kept_in(folder: &Path, picture: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;

    let earlier: Vec<PathBuf> = fs::read_dir(folder)?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    let kept = free_name(folder, picture);

    fs::copy(picture, &kept)?;

    for path in earlier {
        let _ = fs::remove_file(path);
    }

    Ok(kept)
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use super::kept_in;

    #[test]
    fn only_the_last_picture_is_kept_and_never_under_the_name_of_the_one_before() {
        let folder = env::temp_dir().join(format!("vde-wall-{}", process::id()));
        let picture = env::temp_dir().join(format!("vde-wall-{}.png", process::id()));

        fs::write(&picture, "a picture").unwrap();

        let first = kept_in(&folder, &picture).unwrap();
        let second = kept_in(&folder, &picture).unwrap();

        assert_ne!(first, second);
        assert!(!first.exists());
        assert_eq!(fs::read_to_string(&second).unwrap(), "a picture");

        fs::remove_dir_all(folder).unwrap();
        fs::remove_file(picture).unwrap();
    }
}
