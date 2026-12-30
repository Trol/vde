use std::{
    collections::HashMap,
    env,
    io::{self, BufReader, Read, Write},
    path::PathBuf,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

use parking_lot::Mutex;
use rustix::process::{DumpableBehavior, set_dumpable_behavior};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use vde_programs::Mimes;

use crate::{
    bin::Bin,
    copying::{Going, Told},
    error::{Error, Result},
    folder::Folder,
    said,
    share::{self, ToJoin},
    trouble::Trouble,
    work::{Outcome, Work},
};

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
enum Request {
    Read(u64, #[serde(with = "said::path")] PathBuf),
    Do(u64, Work),
    Stop(u64),
}

#[derive(Deserialize, Serialize)]
enum Errand {
    Join(ToJoin),
    PartWith(#[serde(with = "said::path")] PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Answer {
    IsReady,
    Read(u64, std::result::Result<Folder, Trouble>),
    GoesOn(u64, Told),
    IsDone(u64, Outcome),
    IsGone,
}

#[derive(Clone, Debug)]
pub struct Helper {
    asks: Sender<Request>,
}

impl Helper {
    pub fn started(told: impl Fn(Answer) -> bool + Send + 'static) -> Result<Self> {
        let (mut child, into, from) = started_with(&["files"])?;

        let helper = Self::over(from, into, told);

        thread::spawn(move || child.wait());
        Ok(helper)
    }

    fn over(
        from: impl Read + Send + 'static,
        mut into: impl Write + Send + 'static,
        told: impl Fn(Answer) -> bool + Send + 'static,
    ) -> Self {
        let (asks, asked): (Sender<Request>, Receiver<Request>) = channel();

        thread::spawn(move || {
            for request in asked {
                if say(&mut into, &request).is_err() {
                    return;
                }
            }
        });
        thread::spawn(move || {
            let mut from = BufReader::new(from);

            while let Ok(answer) = hear(&mut from) {
                if !told(answer) {
                    return false;
                }
            }

            told(Answer::IsGone)
        });

        Self { asks }
    }

    pub fn read(&self, number: u64, path: PathBuf) {
        let _ = self.asks.send(Request::Read(number, path));
    }

    pub fn does(&self, number: u64, work: Work) {
        let _ = self.asks.send(Request::Do(number, work));
    }

    pub fn stop(&self, number: u64) {
        let _ = self.asks.send(Request::Stop(number));
    }
}

pub fn serve(from: impl Read, into: impl Write + Send + 'static) -> Result<()> {
    let mut from = BufReader::new(from);
    let into = Arc::new(Mutex::new(into));
    let going: Arc<Mutex<HashMap<u64, Arc<Going>>>> = Arc::default();
    let mimes = Arc::new(Mimes::load());

    say(&mut *into.lock(), &Answer::IsReady)?;

    loop {
        let request = match hear(&mut from) {
            Ok(request) => request,
            Err(Error::NotHelped { .. }) => break,
            Err(error) => return Err(error),
        };
        let (into, mimes, all) = (Arc::clone(&into), Arc::clone(&mimes), Arc::clone(&going));

        match request {
            Request::Read(number, path) => {
                thread::spawn(move || {
                    let read = Folder::read(path, &mimes).map_err(Trouble::from);

                    say(&mut *into.lock(), &Answer::Read(number, read))
                });
            }

            Request::Do(number, work) => {
                let says = Arc::clone(&into);
                let going = Arc::new(Going::new(move |told| {
                    let _ = say(&mut *says.lock(), &Answer::GoesOn(number, told));
                }));

                all.lock().insert(number, Arc::clone(&going));
                thread::spawn(move || {
                    let outcome = work.done_by(&Bin::of_the_person(), &going);

                    all.lock().remove(&number);
                    say(&mut *into.lock(), &Answer::IsDone(number, outcome))
                });
            }

            Request::Stop(number) => {
                if let Some(going) = all.lock().get(&number) {
                    going.stop();
                }
            }
        }
    }

    for going in going.lock().values() {
        going.stop();
    }

    Ok(())
}

pub fn join(to_join: ToJoin) -> std::result::Result<PathBuf, Trouble> {
    run(&Errand::Join(to_join))
}

pub fn part_with(share: PathBuf) -> std::result::Result<PathBuf, Trouble> {
    run(&Errand::PartWith(share))
}

pub fn serve_shares(mut from: impl Read, mut into: impl Write) -> Result<()> {
    let done = match hear(&mut from)? {
        Errand::Join(to_join) => to_join.join(),
        Errand::PartWith(path) => share::part_with(&path).map(|()| path),
    };

    say(&mut into, &done.map_err(Trouble::from))
}

fn run(errand: &Errand) -> std::result::Result<PathBuf, Trouble> {
    const DISMISSED: i32 = 126;
    const REFUSED: i32 = 127;

    let (mut child, mut into, mut from) = started_with(&["shares"])?;

    let answer = say(&mut into, errand).and_then(|()| hear(&mut from));
    let ended = child.wait().ok().and_then(|ended| ended.code());

    match (answer, ended) {
        (Err(_), Some(DISMISSED | REFUSED)) => Err(Error::NotAllowed.into()),
        (answer, _) => answer?,
    }
}

fn started_with(arguments: &[&str]) -> Result<(Child, ChildStdin, ChildStdout)> {
    let refused = |source| Error::NotHelped { source };

    set_dumpable_behavior(DumpableBehavior::NotDumpable).map_err(|errno| refused(errno.into()))?;

    let program = env::current_exe()
        .map_err(refused)?
        .with_file_name("vde-helper");
    let mut child = Command::new("pkexec")
        .arg("--disable-internal-agent")
        .arg(program)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(refused)?;

    match (child.stdin.take(), child.stdout.take()) {
        (Some(into), Some(from)) => Ok((child, into, from)),
        _ => Err(refused(io::ErrorKind::BrokenPipe.into())),
    }
}

fn say(into: &mut impl Write, said: &impl Serialize) -> Result<()> {
    let bytes = postcard::to_stdvec(said).map_err(|source| Error::NotUnderstood { source })?;
    let length = (bytes.len() as u64).to_le_bytes();

    into.write_all(&length)
        .and_then(|()| into.write_all(&bytes))
        .and_then(|()| into.flush())
        .map_err(|source| Error::NotHelped { source })
}

fn hear<T: DeserializeOwned>(from: &mut impl Read) -> Result<T> {
    const MOST: u64 = 1 << 30;

    let lost = |source| Error::NotHelped { source };
    let mut length = [0; 8];

    from.read_exact(&mut length).map_err(lost)?;

    let length = u64::from_le_bytes(length);

    if length > MOST {
        return Err(lost(io::ErrorKind::InvalidData.into()));
    }

    let mut bytes = Vec::new();

    let read = from.take(length).read_to_end(&mut bytes).map_err(lost)?;

    if read as u64 != length {
        return Err(lost(io::ErrorKind::UnexpectedEof.into()));
    }

    postcard::from_bytes(&bytes).map_err(|source| Error::NotUnderstood { source })
}

#[cfg(test)]
mod tests {
    use std::{
        ffi::OsString, fs, io, os::unix::ffi::OsStringExt, path::PathBuf, sync::mpsc::channel,
        thread, time::Duration,
    };

    use super::{Answer, Helper, serve};
    use crate::{
        scratch::Scratch,
        work::{Done, Work},
    };

    #[test]
    fn a_helper_reads_and_works_for_the_one_who_asks_whatever_files_are_called() {
        const LONG: Duration = Duration::from_secs(10);

        let scratch = Scratch::new("helper");
        let odd = scratch
            .at(".")
            .join(OsString::from_vec(vec![b'a', 0xff, b'b']));
        let (requests, asks) = io::pipe().unwrap();
        let (answers, says) = io::pipe().unwrap();

        let serving = thread::spawn(move || serve(requests, says));
        let (says, heard) = channel();
        let helper = Helper::over(answers, asks, move |answer| says.send(answer).is_ok());
        let next = || heard.recv_timeout(LONG).unwrap();

        assert_eq!(next(), Answer::IsReady);

        helper.does(1, Work::MakeAFolder(odd.clone()));

        let Answer::IsDone(1, outcome) = next() else {
            panic!("nothing was done");
        };

        assert!(outcome.failed.is_empty());
        assert!(odd.is_dir());

        fs::write(scratch.at("b.txt"), "b").unwrap();
        helper.read(2, scratch.at("."));

        let Answer::Read(2, Ok(folder)) = next() else {
            panic!("nothing was read");
        };

        helper.does(
            4,
            Work::Rename {
                path: scratch.at("b.txt"),
                name: OsString::from_vec(vec![b'b', 0xff]),
            },
        );

        let Answer::IsDone(4, renamed) = next() else {
            panic!("nothing was renamed");
        };

        assert!(matches!(renamed.done.as_slice(), [Done::Moved { .. }]));

        assert_eq!(folder.entries.len(), 2);

        helper.read(3, PathBuf::from("/nonexistent"));

        assert!(matches!(next(), Answer::Read(3, Err(_))));

        drop(helper);

        assert!(serving.join().unwrap().is_ok());
        assert_eq!(next(), Answer::IsGone);
    }
}
