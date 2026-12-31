use std::{
    env,
    ffi::OsStr,
    fs,
    io::{self, BufRead, BufReader, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, PermissionsExt, symlink},
    },
    path::{Path, PathBuf},
    process::{self, Child, ChildStdout, Command, Stdio},
    sync::{
        Arc, Barrier,
        mpsc::{Receiver, channel},
    },
    thread,
    time::{Duration, Instant},
};

use vde_toolkit::{
    document::{Encoding, Ending, Format, Rope},
    syntax::Language,
};
use vde_work::Stamp;

use super::{
    DAMAGED, Drawer, Heard, KeptText, KeptWriter, Pace, Position, TakenBack, Unkept, new_id,
    stems_in,
};

const LONG: Duration = Duration::from_secs(30);
const AT_ONCE: Pace = Pace {
    rest: Duration::ZERO,
    longest: Duration::ZERO,
};

struct Folder(PathBuf);

struct Other {
    process: Child,
    says: BufReader<ChildStdout>,
}

impl Folder {
    fn new(name: &str) -> Self {
        let folder = env::temp_dir().join(format!("vde-editor-kept-{name}-{}", process::id()));

        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn unsaved(&self) -> PathBuf {
        self.0.join("vde/unsaved")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Other {
    fn started(test: &str, unsaved: &Path) -> Self {
        let mut process = Command::new(env::current_exe().unwrap())
            .args([&format!("kept::tests::{test}"), "--exact", "--nocapture"])
            .env("VDE_EDITOR_KEEPS_IN", unsaved)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();

        let says = BufReader::new(process.stdout.take().unwrap());

        Self { process, says }
    }

    fn said(&mut self) -> String {
        let mut line = String::new();

        loop {
            line.clear();

            assert_ne!(
                self.says.read_line(&mut line).unwrap(),
                0,
                "it said no more"
            );

            if let Some((_, said)) = line.trim_end().split_once("says ") {
                return said.to_owned();
            }
        }
    }

    fn told(&mut self, what: &str) {
        writeln!(self.process.stdin.as_mut().unwrap(), "{what}").unwrap();
    }
}

impl Drop for Other {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn text(text: &str) -> KeptText {
    KeptText {
        path: None,
        number: 1,
        chosen: None,
        format: Format::default(),
        stamp: None,
        text: Rope::from(text),
    }
}

fn held(kept: &KeptText) -> String {
    kept.text.slice(0..kept.text.len())
}

fn writer(unsaved: &Path, pace: Pace) -> (KeptWriter, Receiver<Heard>) {
    let (heard, hears) = channel();
    let writer = KeptWriter::started(unsaved.to_path_buf(), pace, move |news| {
        let _ = heard.send(news);
    });

    (writer, hears)
}

fn taken_back(writer: &KeptWriter, hears: &Receiver<Heard>) -> TakenBack {
    writer.take_back();

    match hears.recv_timeout(LONG) {
        Ok(Heard::TakenBack(taken)) => taken,
        other => panic!("{other:?}"),
    }
}

fn left_by_one_that_is_gone(unsaved: &Path, texts: &[&str]) {
    let (writer, _hears) = writer(unsaved, AT_ONCE);

    for (order, written) in texts.iter().enumerate() {
        let position = Position {
            order,
            anchor: 0,
            head: written.len(),
        };

        writer.keep(new_id(), text(written), position);
    }
}

fn files_in(unsaved: &Path, ending: &str) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(unsaved)
        .into_iter()
        .flatten()
        .flat_map(|folder| fs::read_dir(folder.unwrap().path()).into_iter().flatten())
        .map(|file| file.unwrap().path())
        .filter(|file| file.to_string_lossy().ends_with(ending))
        .collect();

    files.sort();
    files
}

fn wait_for_a_text(unsaved: &Path) {
    let since = Instant::now();

    while files_in(unsaved, ".text").is_empty() {
        assert!(since.elapsed() < LONG, "nothing was written");

        thread::sleep(Duration::from_millis(5));
    }
}

fn told_to_go_on() {
    io::stdin().read_line(&mut String::new()).unwrap();
}

#[test]
fn a_kept_text_is_read_as_it_was_written_and_what_was_cut_off_or_changed_is_not() {
    let folder = Folder::new("format");
    let file = folder.0.join("a.txt");

    fs::write(&file, "x").unwrap();

    let kept = KeptText {
        path: Some(PathBuf::from(OsStr::from_bytes(b"/a\nodd \xff name"))),
        number: 3,
        chosen: Some(Language::Plain),
        format: Format {
            encoding: Encoding::Utf16 { is_big: true },
            ending: Ending::CrLf,
        },
        stamp: Stamp::of(&file).unwrap(),
        text: Rope::from(&*"one\r\ntwo \u{1f389}\r\n".repeat(400)),
    };
    let mut bytes = Vec::new();

    kept.write_to(&mut bytes).unwrap();

    let read = KeptText::read_from(&bytes).unwrap();

    assert_eq!(read.path, kept.path);
    assert_eq!(
        (read.number, read.chosen, read.format, read.stamp),
        (kept.number, kept.chosen, kept.format, kept.stamp)
    );
    assert_eq!(held(&read), held(&kept));

    for length in 0..bytes.len() {
        assert!(KeptText::read_from(&bytes[..length]).is_none(), "{length}");
    }

    let mut changed = bytes.clone();

    *changed.last_mut().unwrap() ^= 1;

    assert!(KeptText::read_from(&changed).is_none());
    assert!(KeptText::read_from(&[bytes, b"more".to_vec()].concat()).is_none());
}

#[test]
fn what_is_kept_can_be_read_by_nobody_else_and_goes_once_it_is_forgotten() {
    let folder = Folder::new("private");
    let unsaved = folder.unsaved();
    let (writer, hears) = writer(&unsaved, AT_ONCE);
    let id = new_id();

    writer.keep(id, text("secret"), Position::default());
    wait_for_a_text(&unsaved);
    drop(writer);

    let rights = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o7777;
    let kept = files_in(&unsaved, "");

    assert_eq!(rights(&unsaved), 0o700);
    assert_eq!(rights(kept[0].parent().unwrap()), 0o700);
    assert!(kept.iter().all(|file| rights(file) == 0o600), "{kept:?}");
    assert_eq!(files_in(&unsaved, ".new"), Vec::<PathBuf>::new());

    let (writer, hears_again) = self::writer(&unsaved, AT_ONCE);

    let taken = taken_back(&writer, &hears_again);

    writer.forget(taken.texts[0].id);
    drop(writer);

    assert_eq!(fs::read_dir(&unsaved).unwrap().count(), 0);
    assert!(hears.try_recv().is_err());
}

#[test]
fn a_text_is_written_once_the_keys_rest() {
    let folder = Folder::new("rest");
    let unsaved = folder.unsaved();
    let pace = Pace {
        rest: Duration::from_millis(50),
        longest: LONG * 100,
    };

    let (writer, _hears) = writer(&unsaved, pace);

    writer.keep(new_id(), text("rested"), Position::default());
    wait_for_a_text(&unsaved);
}

#[test]
fn a_text_is_written_while_somebody_types_without_pause() {
    let folder = Folder::new("without-pause");
    let unsaved = folder.unsaved();
    let pace = Pace {
        rest: LONG * 100,
        longest: Duration::from_millis(100),
    };

    let (writer, _hears) = writer(&unsaved, pace);
    let (id, since) = (new_id(), Instant::now());

    while files_in(&unsaved, ".text").is_empty() {
        assert!(since.elapsed() < LONG, "nothing was written");

        writer.keep(id, text("typed"), Position::default());
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn what_still_waits_is_written_when_the_editor_ends() {
    let folder = Folder::new("ends");
    let unsaved = folder.unsaved();
    let pace = Pace {
        rest: LONG * 100,
        longest: LONG * 100,
    };

    let (writer, _hears) = writer(&unsaved, pace);

    writer.keep(new_id(), text("last words"), Position::default());
    drop(writer);

    assert_eq!(files_in(&unsaved, ".text").len(), 1);
}

#[test]
fn a_text_of_a_process_that_was_killed_comes_back_and_that_of_a_running_one_is_left_alone() {
    if let Some(unsaved) = env::var_os("VDE_EDITOR_KEEPS_IN") {
        let unsaved = PathBuf::from(unsaved);
        let (writer, _hears) = writer(&unsaved, AT_ONCE);

        writer.keep(new_id(), text("typed before the kill"), Position::default());
        wait_for_a_text(&unsaved);
        println!("says kept");
        told_to_go_on();
        return;
    }

    let folder = Folder::new("killed");
    let unsaved = folder.unsaved();
    let mut other = Other::started(
        "a_text_of_a_process_that_was_killed_comes_back_and_that_of_a_running_one_is_left_alone",
        &unsaved,
    );

    assert_eq!(other.said(), "kept");

    let (writer, hears) = writer(&unsaved, AT_ONCE);

    assert_eq!(taken_back(&writer, &hears).texts.len(), 0);

    other.process.kill().unwrap();
    other.process.wait().unwrap();

    let taken = taken_back(&writer, &hears);

    assert_eq!(taken.texts.len(), 1);
    assert_eq!(held(&taken.texts[0].kept), "typed before the kill");
    assert_eq!(files_in(&unsaved, ".text").len(), 1);
}

#[test]
fn of_two_processes_that_reach_for_one_text_at_once_one_alone_takes_it() {
    if let Some(unsaved) = env::var_os("VDE_EDITOR_KEEPS_IN") {
        let (writer, hears) = writer(&PathBuf::from(unsaved), AT_ONCE);

        println!("says ready");
        told_to_go_on();
        println!("says {}", taken_back(&writer, &hears).texts.len());
        told_to_go_on();
        return;
    }

    for round in 0..8 {
        let folder = Folder::new(&format!("raced-{round}"));
        let unsaved = folder.unsaved();

        left_by_one_that_is_gone(&unsaved, &["only once"]);

        let mut others = [(), ()].map(|()| {
            Other::started(
                "of_two_processes_that_reach_for_one_text_at_once_one_alone_takes_it",
                &unsaved,
            )
        });

        for other in &mut others {
            assert_eq!(other.said(), "ready");
        }

        for other in &mut others {
            other.told("go");
        }

        let mut taken = others.each_mut().map(Other::said);

        taken.sort();

        assert_eq!(taken, ["0", "1"], "round {round}");
        assert_eq!(files_in(&unsaved, ".text").len(), 1);
    }
}

#[test]
fn many_that_reach_for_what_is_left_at_once_share_it_out_without_taking_anything_twice() {
    for round in 0..50 {
        let folder = Folder::new(&format!("shared-{round}"));
        let unsaved = folder.unsaved();

        left_by_one_that_is_gone(&unsaved, &["a", "b", "c"]);
        left_by_one_that_is_gone(&unsaved, &["d"]);

        let start = Arc::new(Barrier::new(6));
        let others: Vec<_> = (0..6)
            .map(|_| {
                let (unsaved, start) = (unsaved.clone(), Arc::clone(&start));

                thread::spawn(move || {
                    let mut drawer = Drawer::over(unsaved);

                    start.wait();

                    let taken = drawer.take_back(&mut |error| panic!("{error}"));

                    (drawer, taken)
                })
            })
            .collect();
        let done: Vec<_> = others
            .into_iter()
            .map(|other| other.join().unwrap())
            .collect();
        let mut all: Vec<String> = done
            .iter()
            .flat_map(|(_, taken)| taken.texts.iter().map(|restored| held(&restored.kept)))
            .collect();

        all.sort();

        assert_eq!(all, ["a", "b", "c", "d"], "round {round}");
    }
}

#[test]
fn a_damaged_file_is_put_aside_and_the_others_come_back_in_their_order() {
    let folder = Folder::new("damaged");
    let unsaved = folder.unsaved();

    left_by_one_that_is_gone(&unsaved, &["first", "cut off", "rubbish", "last"]);

    let written = files_in(&unsaved, ".text");
    let whole = fs::read(&written[1]).unwrap();

    fs::write(&written[1], &whole[..whole.len() - 1]).unwrap();
    fs::write(&written[2], b"\xff\x00 rubbish").unwrap();
    fs::write(files_in(&unsaved, ".position")[3].as_path(), "nonsense").unwrap();

    let (writer, hears) = writer(&unsaved, AT_ONCE);

    let taken = taken_back(&writer, &hears);
    let back: Vec<String> = taken
        .texts
        .iter()
        .map(|restored| held(&restored.kept))
        .collect();

    assert_eq!(back, ["first", "last"]);
    assert_eq!(taken.damaged, 2);
    assert_eq!(taken.damaged_in, unsaved.join(DAMAGED));
    assert_eq!(fs::read_dir(unsaved.join(DAMAGED)).unwrap().count(), 2);
    assert_eq!(taken_back(&writer, &hears).damaged, 0);
}

#[test]
fn a_text_that_was_only_partly_in_place_when_its_process_ended_is_still_found() {
    let folder = Folder::new("unrenamed");
    let unsaved = folder.unsaved();

    left_by_one_that_is_gone(&unsaved, &["not yet renamed"]);

    let written = files_in(&unsaved, ".text").remove(0);

    fs::rename(&written, written.with_extension("text.new")).unwrap();

    let (writer, hears) = writer(&unsaved, AT_ONCE);

    let taken = taken_back(&writer, &hears);

    assert_eq!(held(&taken.texts[0].kept), "not yet renamed");
    assert_eq!(files_in(&unsaved, ".new"), Vec::<PathBuf>::new());
}

#[test]
fn of_an_old_and_a_new_version_the_newer_is_taken_if_it_is_whole_and_the_other_goes() {
    let mut whole = Vec::new();

    text("newer").write_to(&mut whole).unwrap();

    for (newer, expected) in [(&whole[..], "newer"), (&whole[..whole.len() - 2], "older")] {
        let folder = Folder::new(&format!("versions-{expected}"));
        let unsaved = folder.unsaved();

        left_by_one_that_is_gone(&unsaved, &["older"]);

        let written = files_in(&unsaved, ".text").remove(0);

        fs::write(written.with_extension("text.new"), newer).unwrap();

        let (writer, hears) = writer(&unsaved, AT_ONCE);

        let taken = taken_back(&writer, &hears);

        assert_eq!(taken.texts.len(), 1);
        assert_eq!(held(&taken.texts[0].kept), expected);
        assert_eq!(taken.damaged, 0);
        assert_eq!(files_in(&unsaved, ".new"), Vec::<PathBuf>::new());
        assert_eq!(files_in(&unsaved, ".text").len(), 1);
        assert_eq!(fs::read_dir(&unsaved).unwrap().count(), 1);
    }
}

#[test]
fn a_folder_that_another_process_is_still_making_is_left_alone() {
    let folder = Folder::new("unready");
    let unsaved = folder.unsaved();
    let unready = unsaved.join(".1-2");

    fs::create_dir_all(&unready).unwrap();

    let (writer, hears) = writer(&unsaved, AT_ONCE);

    assert_eq!(taken_back(&writer, &hears).texts.len(), 0);
    assert!(unready.exists());
}

#[test]
fn a_full_disk_is_told_of_once_and_what_could_not_be_written_is_written_later() {
    let folder = Folder::new("full");
    let unsaved = folder.unsaved();
    let (writer, hears) = writer(&unsaved, AT_ONCE);
    let (first, second, third) = (new_id(), new_id(), new_id());

    writer.keep(first, text("fits"), Position::default());
    wait_for_a_text(&unsaved);

    let own = files_in(&unsaved, ".text")[0]
        .parent()
        .unwrap()
        .to_path_buf();
    let is_full = |id| symlink("/dev/full", own.join(format!("{id}.text.new"))).unwrap();
    let inode = |id| fs::metadata(own.join(format!("{id}.text"))).unwrap().ino();

    is_full(second);
    writer.keep(second, text("no room"), Position::default());

    assert!(matches!(
        hears.recv_timeout(LONG),
        Ok(Heard::NotKept(Unkept::Write { .. }))
    ));

    is_full(third);

    let untouched = inode(first);

    writer.keep(third, text("no room either"), Position::default());
    writer.keep_the_position(first, Position::default());
    drop(writer);

    assert!(hears.try_recv().is_err());
    assert_eq!(inode(first), untouched);
    assert_eq!(stems_in(&own), [first, second, third].into());
}

#[test]
fn a_folder_that_belongs_to_somebody_else_is_not_written_into() {
    let (writer, hears) = writer("/vde-not-ours/unsaved".as_ref(), AT_ONCE);

    writer.keep(new_id(), text("mine"), Position::default());

    assert!(matches!(
        hears.recv_timeout(LONG),
        Ok(Heard::NotKept(Unkept::NotOurs { .. }))
    ));
    assert!(!Path::new("/vde-not-ours").exists());
}
