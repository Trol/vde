use std::time::{Duration, SystemTime, UNIX_EPOCH};

use zbus::OwnedObjectPath;

use crate::{
    disk::Disk,
    objects::{JOB, Objects, Said, taken, written},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    Erases,
    Formats,
    Resizes,
    Checks,
    Mends,
    Tests,
    Opens,
    Closes,
    Else,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub task: Task,
    pub share: Option<f32>,
    pub bytes: u64,
    pub left: Option<Duration>,
    pub can_be_stopped: bool,
    pub(crate) path: OwnedObjectPath,
    touches: Vec<OwnedObjectPath>,
}

impl Job {
    pub(crate) fn all_in(objects: &Objects) -> Vec<Self> {
        let mut all: Vec<Self> = objects
            .iter()
            .filter_map(|(path, about)| Some(Self::of(path, about.get(JOB)?)))
            .collect();

        all.sort_by_cached_key(|job| job.path.to_string());
        all
    }

    fn of(path: &OwnedObjectPath, said: &Said) -> Self {
        let is_known = taken(said, "ProgressValid").unwrap_or(false);
        let ends = taken::<u64>(said, "ExpectedEndTime").filter(|ends| *ends > 0);

        Self {
            task: Task::of(&written(said, "Operation")),
            share: taken::<f64>(said, "Progress")
                .filter(|_| is_known)
                .map(|share| share.clamp(0.0, 1.0) as f32),
            bytes: taken(said, "Bytes").unwrap_or_default(),
            left: ends.and_then(|ends| {
                (UNIX_EPOCH + Duration::from_micros(ends))
                    .duration_since(SystemTime::now())
                    .ok()
            }),
            can_be_stopped: taken(said, "Cancelable").unwrap_or(false),
            path: path.clone(),
            touches: taken(said, "Objects").unwrap_or_default(),
        }
    }

    pub fn is_on(&self, disk: &Disk) -> bool {
        self.touches.iter().any(|touched| {
            *touched == disk.block
                || disk.drive.as_ref() == Some(touched)
                || disk
                    .parts()
                    .iter()
                    .any(|part| part.block == *touched || part.opened.as_ref() == Some(touched))
        })
    }
}

impl Task {
    fn of(operation: &str) -> Self {
        match operation {
            "format-erase"
            | "ata-secure-erase"
            | "ata-enhanced-secure-erase"
            | "nvme-sanitize"
            | "nvme-format-ns" => Self::Erases,

            "format-mkfs" | "partition-create" | "partition-delete" | "partition-modify" => {
                Self::Formats
            }

            "filesystem-resize" | "encrypted-resize" => Self::Resizes,
            "filesystem-check" => Self::Checks,
            "filesystem-repair" => Self::Mends,
            "ata-smart-selftest" | "nvme-selftest" => Self::Tests,

            "filesystem-mount" | "encrypted-unlock" | "swapspace-start" | "loop-setup" => {
                Self::Opens
            }

            "filesystem-unmount" | "encrypted-lock" | "swapspace-stop" | "drive-eject"
            | "cleanup" => Self::Closes,
            _ => Self::Else,
        }
    }
}
