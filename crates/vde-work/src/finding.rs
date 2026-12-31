use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs::{self, DirEntry, FileType},
    io::Read,
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use parking_lot::{Condvar, Mutex};
use rustix::fs::OFlags;
use vde_programs::Mimes;

use crate::{
    copying::is_a_part,
    documents::{Document, MOST_READ_OF_A_DOCUMENT},
    folder::{Entry, UNKNOWN},
    mounts::Mounts,
    sought::{Sought, folded},
};

pub const MOST_FOUND: usize = 5000;

pub const MOST_LOOKED_INSIDE: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug, Default)]
pub struct Finding {
    pub root: PathBuf,
    pub sought: Sought,
    pub shows_hidden: bool,
    pub looks_inside: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Found {
    pub entries: Vec<Entry>,
    pub kinds: HashMap<String, String>,
    pub is_done: bool,
    pub is_cut_short: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Stop(Arc<AtomicBool>);

#[derive(Default)]
struct Waiting {
    soon: VecDeque<PathBuf>,
    late: VecDeque<PathBuf>,
    busy_soon: usize,
    busy_late: usize,
    at_work: usize,
    found: Vec<Entry>,
    many_found: usize,
    is_cut_short: bool,
}

struct Walk<'a> {
    finding: &'a Finding,
    mimes: &'a Mimes,
    mounts: &'a Mounts,
    stop: &'a Stop,
    elsewhere: HashSet<PathBuf>,
    is_made_up: bool,
    is_halted: AtomicBool,
    seen: Mutex<HashSet<(u64, u64)>>,
    looked_into: AtomicUsize,
    waiting: Mutex<Waiting>,
    changed: Condvar,
}

impl Stop {
    pub fn stop(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

impl Walk<'_> {
    fn is_over(&self) -> bool {
        self.stop.is_stopped() || self.is_halted.load(Ordering::Acquire)
    }

    fn next_folder(&self) -> Option<(PathBuf, bool)> {
        const LOOKS_FOR_A_STOP: Duration = Duration::from_millis(50);

        let mut waiting = self.waiting.lock();

        loop {
            if self.is_over() {
                return None;
            }

            if let Some(folder) = waiting.soon.pop_front() {
                waiting.busy_soon += 1;
                return Some((folder, false));
            }

            if waiting.busy_soon == 0
                && let Some(folder) = waiting.late.pop_front()
            {
                waiting.busy_late += 1;
                return Some((folder, true));
            }

            if waiting.busy_soon == 0 && waiting.busy_late == 0 {
                return None;
            }

            self.changed.wait_for(&mut waiting, LOOKS_FOR_A_STOP);
        }
    }

    fn walk(&self) {
        let _ = rustix::process::nice(10);

        while let Some((folder, is_late)) = self.next_folder() {
            let (soon, late) = self.look_through(&folder, is_late);

            let mut waiting = self.waiting.lock();

            waiting.soon.extend(soon);
            waiting.late.extend(late);

            if is_late {
                waiting.busy_late -= 1;
            } else {
                waiting.busy_soon -= 1;
            }

            self.changed.notify_all();
        }

        self.waiting.lock().at_work -= 1;
        self.changed.notify_all();
    }

    fn look_through(&self, below: &Path, is_late: bool) -> (Vec<PathBuf>, Vec<PathBuf>) {
        const LAST: [&str; 8] = [
            "node_modules",
            "target",
            ".git",
            ".hg",
            ".svn",
            ".cache",
            ".venv",
            "__pycache__",
        ];

        let (mut soon, mut late) = (Vec::new(), Vec::new());
        let is_the_root = below.as_os_str().is_empty();
        let path = if is_the_root {
            self.finding.root.clone()
        } else {
            self.finding.root.join(below)
        };

        let about = if is_the_root {
            fs::metadata(&path)
        } else {
            fs::symlink_metadata(&path)
        };
        let Ok(about) = about else {
            return (soon, late);
        };

        if !about.is_dir() || !self.seen.lock().insert((about.dev(), about.ino())) {
            return (soon, late);
        }

        let Ok(reading) = fs::read_dir(&path) else {
            return (soon, late);
        };

        for entry in reading.flatten() {
            if self.is_over() {
                break;
            }

            let name = entry.file_name();
            let is_hidden = name.as_bytes().starts_with(b".") || name.as_bytes().ends_with(b"~");

            if (is_hidden && !self.finding.shows_hidden) || is_a_part(&name) {
                continue;
            }

            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let below = below.join(&name);

            let is_elsewhere = kind.is_dir() && self.elsewhere.contains(&below);

            if kind.is_dir() && !is_elsewhere {
                if is_late || LAST.iter().any(|last| name.as_bytes() == last.as_bytes()) {
                    late.push(below.clone());
                } else {
                    soon.push(below.clone());
                }
            }

            let shown = name.to_string_lossy();
            let missing = self.finding.sought.missing_in(&shown);

            if !missing.is_empty()
                && !(self.finding.looks_inside
                    && !self.is_made_up
                    && kind.is_file()
                    && self.holds(&entry.path(), &missing))
            {
                continue;
            }

            self.keep(self.entry_of(&entry, kind, below, is_elsewhere));
        }

        (soon, late)
    }

    fn keep(&self, entry: Entry) {
        let mut waiting = self.waiting.lock();

        if waiting.many_found == MOST_FOUND {
            waiting.is_cut_short = true;
            self.is_halted.store(true, Ordering::Release);
        } else {
            waiting.many_found += 1;
            waiting.found.push(entry);
        }

        self.changed.notify_all();
    }

    fn entry_of(
        &self,
        entry: &DirEntry,
        kind: FileType,
        below: PathBuf,
        is_elsewhere: bool,
    ) -> Entry {
        const MOST_LOOKED_INTO: usize = 200;

        let name = entry.file_name();

        let mut found = if is_elsewhere {
            Entry::unasked(name, self.mimes)
        } else {
            let is_link = kind.is_symlink();
            let of_the_link = entry.metadata().ok();

            let about = if !is_link {
                of_the_link.clone()
            } else if self.mounts.can_be_asked(&entry.path()) {
                fs::metadata(entry.path()).ok()
            } else {
                of_the_link.clone()
            };
            let changed = about
                .as_ref()
                .or(of_the_link.as_ref())
                .map(|about| about.mtime());
            let holds_something = about
                .as_ref()
                .is_some_and(|about| about.is_file() && about.len() > 0);
            let mut found = Entry::new(name, about.as_ref(), is_link, self.mimes);

            if found.kind == UNKNOWN
                && holds_something
                && !self.is_made_up
                && self.looked_into.fetch_add(1, Ordering::Relaxed) < MOST_LOOKED_INTO
            {
                found.kind = self.mimes.of_a_file(&entry.path());
            }

            found.changed = changed.unwrap_or_default();
            found
        };

        found.name = below.into_os_string();
        found
    }

    fn holds(&self, path: &Path, words: &[&str]) -> bool {
        const AT_ONCE: usize = 64 * 1024;

        let opened = fs::OpenOptions::new()
            .read(true)
            .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY).bits() as i32)
            .open(path);
        let Ok(mut file) = opened else {
            return false;
        };
        let Ok(about) = file.metadata() else {
            return false;
        };

        if let Some(document) = Document::called(path) {
            return about.is_file()
                && about.len() <= MOST_READ_OF_A_DOCUMENT
                && document
                    .text(file, MOST_LOOKED_INSIDE)
                    .is_some_and(|text| has_all(text, words));
        }

        if !about.is_file() || about.len() == 0 || about.len() > MOST_LOOKED_INSIDE {
            return false;
        }

        let mut bytes = Vec::with_capacity(about.len() as usize + AT_ONCE);
        let mut wide = None;

        loop {
            if self.is_over() || bytes.len() as u64 > MOST_LOOKED_INSIDE {
                return false;
            }

            let before = bytes.len();
            let Ok(read) = (&mut file).take(AT_ONCE as u64).read_to_end(&mut bytes) else {
                return false;
            };

            if read == 0 {
                break;
            }

            let wide = *wide.get_or_insert_with(|| wide_mark_of(&bytes));

            if wide.is_none() && bytes[before..].contains(&0) {
                return false;
            }
        }

        has_all(text_of(bytes, wide.flatten()), words)
    }
}

pub fn find(finding: &Finding, mimes: &Mimes, stop: &Stop, tell: impl FnMut(Found) -> bool) {
    find_with(finding, mimes, &Mounts::now(), stop, tell);
}

pub(crate) fn find_with(
    finding: &Finding,
    mimes: &Mimes,
    mounts: &Mounts,
    stop: &Stop,
    mut tell: impl FnMut(Found) -> bool,
) {
    const MOST_HANDS: usize = 4;
    const BETWEEN_TELLINGS: Duration = Duration::from_millis(60);

    let hands = thread::available_parallelism().map_or(1, |cores| cores.get().min(MOST_HANDS));
    let walk = Walk {
        finding,
        mimes,
        mounts,
        stop,
        elsewhere: mounts.of_another_filesystem_below(&finding.root),
        is_made_up: is_made_up(&finding.root),
        is_halted: AtomicBool::new(false),
        seen: Mutex::default(),
        looked_into: AtomicUsize::new(0),
        waiting: Mutex::new(Waiting {
            soon: VecDeque::from([PathBuf::new()]),
            at_work: hands,
            ..Waiting::default()
        }),
        changed: Condvar::new(),
    };
    let mut kinds_told = HashSet::new();

    thread::scope(|scope| {
        for _ in 0..hands {
            scope.spawn(|| walk.walk());
        }

        loop {
            let (entries, is_done, is_cut_short) = {
                let mut waiting = walk.waiting.lock();

                walk.changed.wait_while(&mut waiting, |waiting| {
                    waiting.found.is_empty() && waiting.at_work > 0
                });
                (
                    std::mem::take(&mut waiting.found),
                    waiting.at_work == 0,
                    waiting.is_cut_short,
                )
            };

            if stop.is_stopped() {
                return;
            }

            let mut kinds = HashMap::new();

            for entry in &entries {
                if kinds_told.insert(entry.kind.clone()) {
                    kinds.insert(entry.kind.clone(), mimes.name_of(&entry.kind));
                }
            }

            let found = Found {
                entries,
                kinds,
                is_done,
                is_cut_short,
            };

            if !tell(found) {
                walk.is_halted.store(true, Ordering::Release);
                return;
            }

            if is_done {
                return;
            }

            let mut waiting = walk.waiting.lock();

            walk.changed.wait_while_for(
                &mut waiting,
                |waiting| waiting.at_work > 0,
                BETWEEN_TELLINGS,
            );
        }
    });
}

fn is_made_up(root: &Path) -> bool {
    ["/proc", "/sys", "/dev"]
        .iter()
        .any(|made_up| root.starts_with(made_up))
        && !root.starts_with("/dev/shm")
}

fn has_all(mut text: String, words: &[&str]) -> bool {
    if text.is_ascii() {
        text.make_ascii_lowercase();
    } else {
        text = folded(&text);
    }

    words.iter().all(|word| text.contains(word))
}

fn wide_mark_of(bytes: &[u8]) -> Option<[u8; 2]> {
    bytes
        .first_chunk::<2>()
        .copied()
        .filter(|mark| matches!(mark, [0xff, 0xfe] | [0xfe, 0xff]))
}

fn text_of(bytes: Vec<u8>, wide: Option<[u8; 2]>) -> String {
    if let Some(mark) = wide {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| {
                if mark == [0xff, 0xfe] {
                    u16::from_le_bytes(pair)
                } else {
                    u16::from_be_bytes(pair)
                }
            })
            .collect();

        return String::from_utf16_lossy(&units);
    }

    String::from_utf8(bytes)
        .unwrap_or_else(|error| error.into_bytes().into_iter().map(char::from).collect())
}

#[cfg(test)]
mod tests {
    use std::{
        fs::{self, File},
        io::Write,
        os::unix::fs::symlink,
        path::Path,
        sync::mpsc::channel,
        thread,
        time::Duration,
    };

    use rustix::fs::{CWD, FileType, Mode, mknodat};
    use vde_programs::{FOLDER, Mimes};
    use zip::{ZipWriter, write::SimpleFileOptions};

    use super::{Finding, Found, MOST_FOUND, MOST_LOOKED_INSIDE, Stop, find_with};
    use crate::{mounts::Mounts, scratch::Scratch, sought::Sought};

    const PATIENCE: Duration = Duration::from_secs(20);

    fn written(root: &Path, name: &str, holds: impl AsRef<[u8]>) {
        let path = root.join(name);

        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, holds).unwrap();
    }

    fn finding(root: &Path, typed: &str) -> Finding {
        Finding {
            root: root.to_path_buf(),
            sought: Sought::of(typed),
            shows_hidden: false,
            looks_inside: false,
        }
    }

    fn inside(root: &Path, typed: &str) -> Finding {
        Finding {
            looks_inside: true,
            ..finding(root, typed)
        }
    }

    fn all(finding: &Finding, mounts: &str) -> Found {
        let (tells, told) = channel();
        let (finding, mounts) = (finding.clone(), Mounts::read(mounts));

        thread::spawn(move || {
            find_with(
                &finding,
                &Mimes::default(),
                &mounts,
                &Stop::default(),
                |found| tells.send(found).is_ok(),
            );
        });

        let mut whole = Found::default();

        while !whole.is_done {
            let found = told.recv_timeout(PATIENCE).expect("the walk ends");

            whole.entries.extend(found.entries);
            whole.kinds.extend(found.kinds);
            whole.is_done = found.is_done;
            whole.is_cut_short = found.is_cut_short;
        }

        whole
    }

    fn names(found: &Found) -> Vec<String> {
        let mut names: Vec<String> = found
            .entries
            .iter()
            .map(|entry| entry.name.to_string_lossy().into_owned())
            .collect();

        names.sort();
        names
    }

    #[test]
    fn what_a_document_says_is_found_and_what_only_its_wrapping_says_is_not() {
        let scratch = Scratch::new("in-documents");
        let mut zip = ZipWriter::new(File::create(scratch.at("Letter.docx")).unwrap());

        for (name, bytes) in [
            (
                "word/document.xml",
                "<w:p><w:t>Dear M</w:t><w:t>ira</w:t></w:p>",
            ),
            ("word/theme/theme1.xml", "<a>wrapping</a>"),
        ] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes.as_bytes()).unwrap();
        }

        zip.finish().unwrap();

        let found = |typed: &str| all(&inside(&scratch.at(""), typed), "").entries.len();

        assert_eq!(found("mira"), 1);
        assert_eq!(found("dear letter"), 1);
        assert_eq!(found("wrapping"), 0);
        assert_eq!(found("document.xml"), 0);
    }

    #[test]
    fn what_lies_below_is_found_and_named_by_the_way_to_it() {
        let scratch = Scratch::new("find-below");
        let root = scratch.at("root");

        written(&root, "report.txt", "a");
        written(&root, "a/b/Report 2024.pdf", "abc");
        written(&root, "a/reports/other.txt", "");
        written(&root, "a/nothing.txt", "");

        let found = all(&finding(&root, "report"), "");

        assert_eq!(
            names(&found),
            ["a/b/Report 2024.pdf", "a/reports", "report.txt"]
        );

        let below = found
            .entries
            .iter()
            .find(|entry| entry.name == "a/b/Report 2024.pdf")
            .unwrap();
        let folder = found
            .entries
            .iter()
            .find(|entry| entry.name == "a/reports")
            .unwrap();

        assert_eq!(below.shown, "Report 2024.pdf");
        assert_eq!(below.size, 3);
        assert!(folder.is_folder);
        assert!(found.kinds.contains_key(FOLDER));
        assert!(!found.is_cut_short);
    }

    #[test]
    fn hidden_files_and_folders_are_left_alone_unless_they_are_shown() {
        let scratch = Scratch::new("find-hidden");
        let root = scratch.at("root");

        written(&root, ".config/wanted", "");
        written(&root, "a/.wanted", "");
        written(&root, "a/wanted~", "");
        written(&root, "a/wanted", "");

        assert_eq!(names(&all(&finding(&root, "wanted"), "")), ["a/wanted"]);

        let shown = Finding {
            shows_hidden: true,
            ..finding(&root, "wanted")
        };

        assert_eq!(
            names(&all(&shown, "")),
            [".config/wanted", "a/.wanted", "a/wanted", "a/wanted~"]
        );
    }

    #[test]
    fn links_are_named_but_never_walked_into_so_none_leads_in_a_circle() {
        let scratch = Scratch::new("find-links");
        let root = scratch.at("root");
        let outside = scratch.at("outside");

        written(&root, "a/wanted", "");
        written(&outside, "wanted too", "");
        symlink(&root, root.join("a/round")).unwrap();
        symlink(&outside, root.join("away")).unwrap();
        symlink(&outside, root.join("wanted link")).unwrap();

        let found = all(&finding(&root, "wanted"), "");

        assert_eq!(names(&found), ["a/wanted", "wanted link"]);
        assert!(
            found
                .entries
                .iter()
                .any(|entry| entry.is_link && entry.is_folder)
        );
    }

    #[test]
    fn another_drive_or_share_below_is_not_walked_into_but_the_same_one_is() {
        let scratch = Scratch::new("find-mounts");
        let root = fs::canonicalize(scratch.at(".")).unwrap().join("root");

        written(&root, "near/wanted", "");
        written(&root, "drive/wanted", "");
        written(&root, "same/wanted", "");
        written(&root, "wanted share/wanted", "");

        let table = format!(
            "22 1 0:20 / / rw - btrfs /dev/a rw\n\
             40 22 8:1 / {0}/drive rw - ext4 /dev/b rw\n\
             41 22 0:20 /x {0}/same rw - btrfs /dev/a rw\n\
             50 22 0:44 / {0}/wanted\\040share rw - cifs //box/photos rw\n",
            root.display()
        );

        assert_eq!(
            names(&all(&finding(&root, "wanted"), &table)),
            ["near/wanted", "same/wanted", "wanted share"]
        );

        let began_there = finding(&root.join("drive"), "wanted");

        assert_eq!(names(&all(&began_there, &table)), ["wanted"]);
    }

    #[test]
    fn the_folders_that_programs_fill_come_after_all_others() {
        let scratch = Scratch::new("find-last");
        let root = scratch.at("root");

        written(&root, "node_modules/wanted", "");
        written(&root, "target/a/wanted", "");
        written(&root, "z/y/x/w/v/wanted", "");

        let found = all(&finding(&root, "wanted"), "");

        assert_eq!(found.entries[0].name, "z/y/x/w/v/wanted");
        assert_eq!(found.entries.len(), 3);
    }

    #[test]
    fn what_is_written_in_text_files_is_found_and_only_there() {
        let scratch = Scratch::new("find-inside");
        let root = scratch.at("root");
        let wide: Vec<u8> = [0xff, 0xfe]
            .into_iter()
            .chain(
                "Invoice for Żabka"
                    .encode_utf16()
                    .flat_map(u16::to_le_bytes),
            )
            .collect();
        let mut long = vec![b'x'; 200 * 1024];

        long.extend_from_slice(b" invoice zabka");

        written(&root, "plain.txt", "An INVOICE\nfor Żabka");
        written(&root, "wide.txt", wide);
        written(&root, "long.log", long);
        written(&root, "latin.txt", b"invoice f\xfcr zabka");
        written(&root, "a/zabka.txt", "the invoice");
        written(&root, "binary", b"invoice zabka\0");
        written(&root, "half.txt", "invoice alone");

        let huge = File::create(root.join("huge.txt")).unwrap();

        huge.set_len(MOST_LOOKED_INSIDE + 1).unwrap();
        fs::write(root.join("kept"), "invoice zabka").unwrap();
        symlink("kept", root.join("link to kept")).unwrap();
        mknodat(
            CWD,
            root.join("pipe"),
            FileType::Fifo,
            Mode::RUSR | Mode::WUSR,
            0,
        )
        .unwrap();

        assert_eq!(
            names(&all(&inside(&root, "invoice zabka"), "")),
            [
                "a/zabka.txt",
                "kept",
                "latin.txt",
                "long.log",
                "plain.txt",
                "wide.txt"
            ]
        );
        assert!(names(&all(&finding(&root, "invoice"), "")).is_empty());
    }

    #[test]
    fn no_more_than_the_most_are_found_and_that_there_are_more_is_said() {
        let scratch = Scratch::new("find-most");
        let root = scratch.at("root");

        fs::create_dir_all(&root).unwrap();

        for number in 0..MOST_FOUND {
            File::create(root.join(format!("wanted {number}"))).unwrap();
        }

        let found = all(&finding(&root, "wanted"), "");

        assert_eq!(found.entries.len(), MOST_FOUND);
        assert!(!found.is_cut_short);

        written(&root, "a/wanted", "");

        let found = all(&finding(&root, "wanted"), "");

        assert_eq!(found.entries.len(), MOST_FOUND);
        assert!(found.is_cut_short);
    }

    #[test]
    fn a_walk_that_is_stopped_says_nothing_more() {
        let scratch = Scratch::new("find-stopped");
        let root = scratch.at("root");

        written(&root, "a/wanted", "");

        let stop = Stop::default();
        let mut told = 0;

        stop.stop();
        find_with(
            &finding(&root, "wanted"),
            &Mimes::default(),
            &Mounts::read(""),
            &stop,
            |_| {
                told += 1;
                true
            },
        );

        assert_eq!(told, 0);
    }
}
