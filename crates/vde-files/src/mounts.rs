use std::{
    collections::VecDeque,
    ffi::OsString,
    fs,
    path::{Component, Path, PathBuf},
};

use crate::drive::{MOUNTED, unescaped};

#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Filesystem(String);

#[derive(Debug)]
struct Mount {
    at: PathBuf,
    filesystem: Filesystem,
    may_not_answer: bool,
}

#[derive(Debug)]
struct Mounts(Vec<Mount>);

impl Filesystem {
    #[cfg(test)]
    pub fn called(name: &str) -> Self {
        Self(name.to_owned())
    }
}

impl Mounts {
    fn read(table: &str) -> Self {
        const DEVICE: usize = 2;
        const PLACE: usize = 4;

        Self(
            table
                .lines()
                .filter_map(|line| {
                    let (mount, source) = line.split_once(" - ")?;
                    let mount: Vec<&str> = mount.split(' ').collect();
                    let format = source.split(' ').next()?;

                    Some(Mount {
                        at: unescaped(mount.get(PLACE)?),
                        filesystem: Filesystem((*mount.get(DEVICE)?).to_owned()),
                        may_not_answer: may_not_answer(format),
                    })
                })
                .collect(),
        )
    }

    fn holding(&self, path: &Path) -> Option<&Mount> {
        self.0
            .iter()
            .filter(|mount| path.starts_with(&mount.at))
            .max_by_key(|mount| mount.at.as_os_str().len())
    }

    fn filesystem_of(
        &self,
        path: &Path,
        read_link: impl Fn(&Path) -> Option<PathBuf>,
    ) -> Filesystem {
        const MOST_LINKS: usize = 40;

        let mut ahead = parts_of(path);
        let mut settled = PathBuf::from("/");
        let mut links = 0;

        while let Some(part) = ahead.pop_front() {
            if part == ".." {
                settled.pop();
                continue;
            }

            let next = settled.join(part);

            if self
                .holding(&next)
                .is_some_and(|mount| mount.may_not_answer)
            {
                settled = next;
                settled.extend(ahead);
                break;
            }

            match read_link(&next).filter(|_| links < MOST_LINKS) {
                Some(target) => {
                    links += 1;

                    if target.is_absolute() {
                        settled = PathBuf::from("/");
                    }

                    let mut through = parts_of(&target);

                    through.append(&mut ahead);
                    ahead = through;
                }

                None => settled = next,
            }
        }

        self.holding(&settled)
            .map(|mount| mount.filesystem.clone())
            .unwrap_or_default()
    }
}

pub fn looked_up() -> impl Fn(&Path) -> Filesystem {
    let mounts = Mounts::read(&fs::read_to_string(MOUNTED).unwrap_or_default());

    move |path| mounts.filesystem_of(path, |link| fs::read_link(link).ok())
}

fn may_not_answer(format: &str) -> bool {
    const OF_ANOTHER: [&str; 13] = [
        "9p", "afs", "autofs", "ceph", "cifs", "coda", "lustre", "ncpfs", "nfs", "nfs4", "smb3",
        "smbfs", "virtiofs",
    ];

    format.starts_with("fuse") || OF_ANOTHER.contains(&format)
}

fn parts_of(path: &Path) -> VecDeque<OsString> {
    path.components()
        .filter_map(|part| match part {
            Component::Normal(name) => Some(name.to_owned()),
            Component::ParentDir => Some(OsString::from("..")),
            Component::Prefix(_) | Component::RootDir | Component::CurDir => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{Filesystem, Mounts};

    const MOUNTS: &str = "\
22 1 0:20 / / rw,noatime shared:1 - btrfs /dev/nvme0n1p2 rw\n\
40 22 8:1 / /run/media/a\\040b rw shared:9 - vfat /dev/sda1 rw\n\
50 22 0:44 / /run/vde/shares/photos rw shared:20 - cifs //box/photos rw\n\
51 22 0:44 / /home/a/photos rw shared:20 - cifs //box/photos rw\n\
60 22 0:50 / /mnt/later rw shared:30 - autofs systemd-1 rw\n\
61 60 0:51 / /mnt/later rw shared:31 - nfs4 box:/export rw\n";

    fn of(path: &str, links: &[(&str, &str)]) -> Filesystem {
        Mounts::read(MOUNTS).filesystem_of(Path::new(path), |asked| {
            assert!(
                !asked.starts_with("/run/vde/shares/photos") && !asked.starts_with("/mnt/later"),
                "{} lies on a share and was asked about",
                asked.display()
            );

            links
                .iter()
                .find(|(link, _)| Path::new(link) == asked)
                .map(|(_, target)| PathBuf::from(target))
        })
    }

    #[test]
    fn a_path_lies_on_what_was_mounted_last_at_the_longest_start_of_it() {
        let named = Filesystem::called;

        assert_eq!(of("/home/a/file", &[]), named("0:20"));
        assert_eq!(of("/run/media/a b/file", &[]), named("8:1"));
        assert_eq!(of("/run/vde/shares/photos/a/b", &[]), named("0:44"));
        assert_eq!(of("/home/a/photos/b", &[]), named("0:44"));
        assert_eq!(of("/mnt/later/b", &[]), named("0:51"));
        assert_eq!(of("/run/vde/shares/photos-more", &[]), named("0:20"));
    }

    #[test]
    fn a_link_into_a_share_is_followed_without_asking_the_share_anything() {
        let links = [
            ("/home/a/near", "/run/media/a b"),
            ("/home/a/far", "../../run/vde/shares/photos"),
            ("/home/a/twice", "far/summer"),
        ];
        let named = Filesystem::called;

        assert_eq!(of("/home/a/near/file", &links), named("8:1"));
        assert_eq!(of("/home/a/far/file", &links), named("0:44"));
        assert_eq!(of("/home/a/twice", &links), named("0:44"));
    }

    #[test]
    fn links_that_lead_in_a_circle_are_given_up() {
        let links = [("/a", "/b"), ("/b", "/a")];

        assert_eq!(of("/a/file", &links), Filesystem::called("0:20"));
    }

    #[test]
    fn without_a_table_all_lies_together() {
        let of = |path: &str| Mounts::read("").filesystem_of(Path::new(path), |_| None);

        assert_eq!(of("/a"), of("/b/c"));
    }
}
