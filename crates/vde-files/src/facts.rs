use std::{
    ffi::OsString,
    fs,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::Path,
};

use vde_picture::Shot;
use vde_programs::Mimes;
use vde_work::{One, Space};

use crate::media::{self, Media};

const MOUNTED: &str = "/proc/self/mountinfo";

#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub kind_name: Option<String>,
    pub space: Option<Space>,
    pub formatted_as: Option<String>,
    pub shot: Option<Shot>,
    pub media: Option<Media>,
}

impl Facts {
    pub fn read(all: &[One], kinds: &[String], mimes: &Mimes) -> Self {
        let kind = kinds
            .first()
            .filter(|first| kinds.iter().all(|kind| kind == *first));
        let only = match all {
            [one] => Some(one),
            _ => None,
        };
        let of_a_file = only.filter(|one| !one.is_folder);
        let starts_with = |start| kind.is_some_and(|kind| kind.starts_with(start));

        Self {
            kind_name: kind.map(|kind| mimes.name_of(kind)),
            space: all.first().and_then(|one| Space::at(&one.path)),
            formatted_as: only
                .filter(|one| one.is_folder && one.points_to.is_none())
                .and_then(|one| {
                    let mounted = fs::read(MOUNTED).ok()?;

                    mounted_at(&mounted, &one.path)
                }),
            shot: of_a_file
                .filter(|_| starts_with("image/"))
                .and_then(|one| vde_picture::shot(&one.path).ok()),
            media: of_a_file
                .filter(|_| starts_with("audio/") || starts_with("video/"))
                .and_then(|one| media::of(&one.path)),
        }
    }
}

fn mounted_at(mounted: &[u8], path: &Path) -> Option<String> {
    mounted
        .split(|byte| *byte == b'\n')
        .filter_map(|line| {
            let mut parts = line.split(|byte| *byte == b' ');

            let at = parts.nth(4)?;
            let kind = parts.skip_while(|part| *part != b"-").nth(1)?;

            (plain(at).as_bytes() == path.as_os_str().as_bytes())
                .then(|| name_of_a_format(&String::from_utf8_lossy(kind)))
        })
        .next_back()
}

fn plain(written: &[u8]) -> OsString {
    let mut plain = Vec::with_capacity(written.len());
    let mut left = written;

    while let Some((first, rest)) = left.split_first() {
        let escaped = rest
            .get(..3)
            .filter(|_| *first == b'\\')
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());

        match escaped {
            Some(byte) => {
                plain.push(byte);
                left = &rest[3..];
            }

            None => {
                plain.push(*first);
                left = rest;
            }
        }
    }

    OsString::from_vec(plain)
}

fn name_of_a_format(kind: &str) -> String {
    match kind {
        "btrfs" => "Btrfs",
        "xfs" => "XFS",
        "zfs" => "ZFS",
        "f2fs" => "F2FS",
        "vfat" => "FAT",
        "exfat" => "exFAT",
        "ntfs" | "ntfs3" => "NTFS",
        "iso9660" => "ISO 9660",
        "tmpfs" => "Held in memory",
        "cifs" | "smb3" => "A share of Windows",
        "nfs" | "nfs4" => "NFS",
        other => other,
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::mounted_at;

    #[test]
    fn what_is_mounted_at_a_folder_is_told_by_how_it_is_formatted() {
        let mounted = b"22 1 0:20 / / rw,relatime shared:1 - btrfs /dev/sda2 rw\n\
            40 22 8:1 / /mnt/my\\040stick rw - vfat /dev/sdb1 rw\n\
            41 22 8:2 / /mnt/old rw - ext4 /dev/sdc1 rw\n\
            broken line\n";
        let of = |path| mounted_at(mounted, Path::new(path));

        assert_eq!(of("/").as_deref(), Some("Btrfs"));
        assert_eq!(of("/mnt/my stick").as_deref(), Some("FAT"));
        assert_eq!(of("/mnt/old").as_deref(), Some("ext4"));
        assert_eq!(of("/mnt"), None);
    }
}
