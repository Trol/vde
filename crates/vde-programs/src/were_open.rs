use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread,
    time::Duration,
};

use crate::{
    entry::{Entry, Group},
    programs::of_a_window,
    used::{state_of_the_desktop, written_whole},
};

#[derive(Debug)]
pub struct WereOpen {
    tells: Sender<Vec<String>>,
}

impl WereOpen {
    pub fn kept() -> Self {
        const AT_REST_AFTER: Duration = Duration::from_secs(3);

        let (tells, told) = channel();

        if let Some(path) = place() {
            thread::spawn(move || keep_up(&told, &path, AT_REST_AFTER));
        }

        Self { tells }
    }

    pub fn are(&self, windows: Vec<String>) {
        let _ = self.tells.send(windows);
    }

    pub fn last_time(entries: &[Entry]) -> Vec<Entry> {
        place()
            .and_then(|path| fs::read_to_string(path).ok())
            .map(|text| come_back(&text, entries))
            .unwrap_or_default()
    }
}

fn place() -> Option<PathBuf> {
    state_of_the_desktop().map(|folder| folder.join("were-open"))
}

fn come_back(text: &str, entries: &[Entry]) -> Vec<Entry> {
    const MOST: usize = 30;

    let mut all: Vec<Entry> = Vec::new();

    for entry in text
        .lines()
        .filter_map(|window| of_a_window(entries, window))
        .filter(|entry| entry.group != Group::Games)
    {
        if all.len() < MOST && all.iter().all(|known| known.id != entry.id) {
            all.push(entry.clone());
        }
    }

    all
}

fn keep_up(told: &Receiver<Vec<String>>, path: &Path, rest: Duration) {
    let mut kept: Option<Vec<String>> = None;

    while let Ok(mut windows) = told.recv() {
        loop {
            match told.recv_timeout(rest) {
                Ok(later) => windows = later,
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }

        if kept.as_ref() == Some(&windows) {
            continue;
        }

        if let Err(error) = keep(path, &windows) {
            eprintln!("vde-programs: which programs are open is not kept: {error}");
        }

        kept = Some(windows);
    }
}

fn keep(path: &Path, windows: &[String]) -> io::Result<()> {
    if windows.is_empty() {
        return match fs::remove_file(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            done => done,
        };
    }

    let lines: String = windows
        .iter()
        .filter(|window| !window.is_empty() && !window.contains(char::is_control))
        .map(|window| format!("{window}\n"))
        .collect();

    written_whole(path, &lines)
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process, sync::mpsc::channel, thread, time::Duration};

    use super::{come_back, keep_up};
    use crate::entry::{Entry, Group};

    fn program(id: &str, group: Group) -> Entry {
        Entry {
            id: id.to_owned(),
            group,
            ..Entry::of_a_command(id.to_owned(), id.to_owned())
        }
    }

    #[test]
    fn what_was_open_comes_back_once_in_its_order_but_no_game_and_nothing_unknown() {
        let entries = [
            program("editor", Group::Tools),
            program("org.example.Mail", Group::Internet),
            program("shooter", Group::Games),
        ];
        let ids: Vec<String> = come_back("mail\neditor\nshooter\ngone\nmail\n", &entries)
            .into_iter()
            .map(|entry| entry.id)
            .collect();

        assert_eq!(ids, ["org.example.Mail", "editor"]);
    }

    #[test]
    fn only_what_stays_open_for_a_while_is_kept_and_what_closes_as_all_ends_is_not_forgotten() {
        const REST: Duration = Duration::from_millis(100);

        let path = env::temp_dir().join(format!("vde-were-open-{}", process::id()));
        let of_the_keeper = path.clone();
        let (tells, told) = channel();
        let open = |windows: &[&str]| {
            tells
                .send(windows.iter().map(|window| (*window).to_owned()).collect())
                .unwrap();
        };

        let keeper = thread::spawn(move || keep_up(&told, &of_the_keeper, REST));

        open(&["editor", "passing"]);
        open(&["editor", "mail", "odd\nname"]);
        thread::sleep(REST * 4);

        assert_eq!(fs::read_to_string(&path).unwrap(), "editor\nmail\n");

        open(&[]);
        drop(tells);
        keeper.join().unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), "editor\nmail\n");

        fs::remove_file(&path).unwrap();
    }
}
