use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

use rustix::fs::{FileType, Mode, OFlags, Stat, fstat, open, stat};
use serde::Deserialize;

use crate::protocols::{Kind, Offered, Protocol};

pub const ADMINISTRATORS_FILE: &str = "/etc/vde/protocols.toml";

const ROOT: u32 = 0;
const WRITABLE_BY_OTHERS: u32 = 0o022;
const LONGEST: u64 = 64 * 1024;

#[derive(Debug, Default)]
pub enum Administrator {
    #[default]
    Silent,
    Ruled(BTreeMap<String, Offered>),
    Unusable(Unusable),
}

#[derive(Debug, thiserror::Error)]
pub enum Unusable {
    #[error("{} could not be read", path.display())]
    NotRead {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{} is no file of rules", path.display())]
    NotParsed {
        path: PathBuf,
        #[source]
        source: Box<toml::de::Error>,
    },
    #[error("{} is no ordinary file", path.display())]
    NotAFile { path: PathBuf },
    #[error("{} belongs to user {owner} and not to the administrator", path.display())]
    OwnedByAnother { path: PathBuf, owner: u32 },
    #[error("{} may be written by others: its mode is {mode:o}", path.display())]
    WritableByOthers { path: PathBuf, mode: u32 },
    #[error("{} is {length} bytes long, far more than rules take", path.display())]
    TooLong { path: PathBuf, length: u64 },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    #[serde(default)]
    protocols: BTreeMap<String, Offered>,
}

impl Administrator {
    pub fn read() -> Self {
        Self::read_at(Path::new(ADMINISTRATORS_FILE), ROOT)
    }

    pub fn read_at(path: &Path, owner: u32) -> Self {
        match fs::symlink_metadata(path) {
            Err(source) if source.kind() == io::ErrorKind::NotFound => Self::Silent,
            _ => rules_at(path, owner).map_or_else(Self::Unusable, Self::Ruled),
        }
    }

    pub fn offered(&self, protocol: &Protocol) -> Offered {
        match self {
            Self::Silent => Offered::Everybody,
            Self::Ruled(rules) => rules.get(protocol.interface).copied().unwrap_or_default(),
            Self::Unusable(_) if protocol.kind == Kind::Power => Offered::Nobody,
            Self::Unusable(_) => Offered::Everybody,
        }
    }
}

fn rules_at(path: &Path, owner: u32) -> Result<BTreeMap<String, Offered>, Unusable> {
    let folder = path.parent().unwrap_or(Path::new("/"));
    let real = fs::canonicalize(path).map_err(not_read(path))?;
    let real_folder = real.parent().unwrap_or(Path::new("/"));

    for folder in [folder, real_folder] {
        let held = stat(folder).map_err(|errno| not_read(folder)(errno.into()))?;

        is_the_administrators(folder, &held, owner)?;
    }

    let file = open(
        &real,
        OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map(File::from)
    .map_err(|errno| not_read(path)(errno.into()))?;
    let held = fstat(&file).map_err(|errno| not_read(path)(errno.into()))?;

    if FileType::from_raw_mode(held.st_mode) != FileType::RegularFile {
        return Err(Unusable::NotAFile {
            path: path.to_path_buf(),
        });
    }

    is_the_administrators(path, &held, owner)?;

    let mut text = String::new();

    file.take(LONGEST + 1)
        .read_to_string(&mut text)
        .map_err(not_read(path))?;

    if text.len() as u64 > LONGEST {
        return Err(Unusable::TooLong {
            path: path.to_path_buf(),
            length: held.st_size.unsigned_abs(),
        });
    }

    toml::from_str::<Written>(&text)
        .map(|written| written.protocols)
        .map_err(|source| Unusable::NotParsed {
            path: path.to_path_buf(),
            source: Box::new(source),
        })
}

fn not_read(path: &Path) -> impl FnOnce(io::Error) -> Unusable {
    let path = path.to_path_buf();

    move |source| Unusable::NotRead { path, source }
}

fn is_the_administrators(path: &Path, held: &Stat, owner: u32) -> Result<(), Unusable> {
    if held.st_uid != owner {
        return Err(Unusable::OwnedByAnother {
            path: path.to_path_buf(),
            owner: held.st_uid,
        });
    }

    let mode = held.st_mode & 0o7777;

    if mode & WRITABLE_BY_OTHERS != 0 {
        return Err(Unusable::WritableByOthers {
            path: path.to_path_buf(),
            mode,
        });
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        os::unix::{
            fs::{PermissionsExt, symlink},
            net::UnixListener,
        },
        path::{Path, PathBuf},
        process,
    };

    use rustix::process::getuid;

    use super::{ADMINISTRATORS_FILE, Administrator, LONGEST, Unusable};
    use crate::protocols::{Offered, PROTOCOLS, Protocol};

    const RULES: &str = "[protocols]\nzwlr_layer_shell_v1 = \"nobody\"\n";

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = env::temp_dir().join(format!("vde-rules-{name}-{}", process::id()));

            fs::create_dir_all(&folder).unwrap();
            may(&folder, 0o755);
            Self(folder)
        }

        fn file(&self, text: &str) -> PathBuf {
            let path = self.0.join("protocols.toml");

            fs::write(&path, text).unwrap();
            may(&path, 0o644);
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            may(&self.0, 0o755);
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn may(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    fn read(path: &Path) -> Administrator {
        Administrator::read_at(path, getuid().as_raw())
    }

    fn refused(administrator: &Administrator) -> &Unusable {
        let Administrator::Unusable(why) = administrator else {
            panic!("{administrator:?}");
        };

        for protocol in PROTOCOLS {
            let offered = administrator.offered(&protocol);
            let is_refused = protocol.choices().len() == 2;

            assert_eq!(
                offered == Offered::Nobody,
                is_refused,
                "{}",
                protocol.interface
            );
        }

        why
    }

    #[test]
    fn a_file_of_the_administrator_turns_off_what_it_names() {
        let folder = Folder::new("kept");

        let read = read(&folder.file(RULES));

        let layers = Protocol::named("zwlr_layer_shell_v1").unwrap();
        let fifo = Protocol::named("wp_fifo_manager_v1").unwrap();

        assert!(matches!(read, Administrator::Ruled(_)), "{read:?}");
        assert_eq!(read.offered(layers), Offered::Nobody);
        assert_eq!(read.offered(fifo), Offered::Everybody);
    }

    #[test]
    fn a_file_that_is_not_there_rules_nothing() {
        let folder = Folder::new("absent");

        for path in [
            folder.0.join("protocols.toml"),
            folder.0.join("none/protocols.toml"),
        ] {
            let read = read(&path);

            assert!(matches!(read, Administrator::Silent), "{read:?}");

            for protocol in PROTOCOLS {
                assert_eq!(read.offered(&protocol), Offered::Everybody);
            }
        }

        assert_eq!(ADMINISTRATORS_FILE, "/etc/vde/protocols.toml");
    }

    #[test]
    fn a_broken_file_refuses_every_power_and_nothing_else() {
        let folder = Folder::new("broken");

        for text in [
            "[protocols\n",
            "[protocols]\nzwlr_layer_shell_v1 = \"no\"\n",
            "[protocol]\nzwlr_layer_shell_v1 = \"nobody\"\n",
            "protocols = 7\n",
        ] {
            let read = read(&folder.file(text));

            assert!(
                matches!(refused(&read), Unusable::NotParsed { .. }),
                "{text}"
            );
        }

        let long = "\n".repeat(LONGEST as usize + 1);
        let read = read(&folder.file(&long));

        assert!(matches!(refused(&read), Unusable::TooLong { .. }));
    }

    #[test]
    fn what_is_there_and_cannot_be_read_refuses_every_power() {
        let folder = Folder::new("unread");
        let path = folder.0.join("protocols.toml");

        symlink(folder.0.join("gone"), &path).unwrap();

        assert!(matches!(refused(&read(&path)), Unusable::NotRead { .. }));

        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        may(&path, 0o755);

        assert!(matches!(refused(&read(&path)), Unusable::NotAFile { .. }));

        fs::remove_dir(&path).unwrap();

        let _listener = UnixListener::bind(&path).unwrap();

        assert!(matches!(refused(&read(&path)), Unusable::NotRead { .. }));

        fs::remove_file(&path).unwrap();
        may(&folder.file(RULES), 0o000);

        if !getuid().is_root() {
            assert!(matches!(refused(&read(&path)), Unusable::NotRead { .. }));
        }
    }

    #[test]
    fn a_file_of_another_is_not_trusted() {
        let folder = Folder::new("another");
        let path = folder.file(RULES);
        let somebody_else = getuid().as_raw().wrapping_add(1);

        let read = Administrator::read_at(&path, somebody_else);

        assert!(matches!(refused(&read), Unusable::OwnedByAnother { .. }));
    }

    #[test]
    fn a_file_or_folder_that_others_may_write_is_not_trusted() {
        let folder = Folder::new("writable");
        let path = folder.file(RULES);

        for (what, mode, back) in [
            (path.as_path(), 0o664, 0o644),
            (path.as_path(), 0o646, 0o644),
            (folder.0.as_path(), 0o775, 0o755),
            (folder.0.as_path(), 0o757, 0o755),
        ] {
            may(what, mode);

            let read = read(&path);

            assert!(
                matches!(refused(&read), Unusable::WritableByOthers { .. }),
                "{mode:o}"
            );

            may(what, back);
        }

        assert!(matches!(read(&path), Administrator::Ruled(_)));
    }

    #[test]
    fn a_link_leads_to_a_file_that_is_looked_at_as_closely() {
        let folder = Folder::new("link");
        let elsewhere = Folder::new("link-to");
        let target = elsewhere.file(RULES);
        let path = folder.0.join("protocols.toml");

        symlink(&target, &path).unwrap();

        assert!(matches!(read(&path), Administrator::Ruled(_)));

        may(&elsewhere.0, 0o777);

        assert!(matches!(
            refused(&read(&path)),
            Unusable::WritableByOthers { .. }
        ));
    }

    #[test]
    fn the_file_of_this_machine_is_trusted_only_as_roots() {
        let folder = Folder::new("roots");
        let path = folder.file(RULES);

        if !getuid().is_root() {
            assert!(matches!(
                refused(&Administrator::read_at(&path, super::ROOT)),
                Unusable::OwnedByAnother { .. }
            ));
        }
    }
}
