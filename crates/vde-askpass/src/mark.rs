use std::{
    fs::{self, DirBuilder},
    hash::{DefaultHasher, Hash, Hasher},
    io,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use vde_work::Missed;

use crate::{caller::Process, memory::Entry};

const SHORT_WHILE: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Memory,
    Person,
}

#[derive(Debug)]
pub struct Mark {
    path: PathBuf,
}

impl Source {
    const fn written(self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::Person => "person",
        }
    }

    pub const fn missed(self) -> Missed {
        match self {
            Self::Memory => Missed::Remembered,
            Self::Person => Missed::Typed,
        }
    }
}

impl Mark {
    pub fn by(runtime_folder: &Path, process: Process, entry: &Entry) -> io::Result<Self> {
        let folder = runtime_folder.join("vde-askpass");

        match DirBuilder::new().mode(0o700).create(&folder) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
            _ => {}
        }

        forgets_the_old(&folder)?;

        let mut hasher = DefaultHasher::new();

        entry.named().hash(&mut hasher);

        Ok(Self {
            path: folder.join(format!(
                "{}-{}-{:016x}",
                process.id,
                process.began,
                hasher.finish()
            )),
        })
    }

    pub fn before(&self) -> Option<Source> {
        let written = fs::read_to_string(&self.path).ok()?;

        [Source::Memory, Source::Person]
            .into_iter()
            .find(|source| source.written() == written)
    }

    pub fn is_answered_by(&self, source: Source) -> io::Result<()> {
        fs::write(&self.path, source.written())
    }
}

fn forgets_the_old(folder: &Path) -> io::Result<()> {
    let now = SystemTime::now();

    for mark in fs::read_dir(folder)? {
        let mark = mark?;
        let is_old = mark
            .metadata()
            .and_then(|about| about.modified())
            .is_ok_and(|then| now.duration_since(then).is_ok_and(|age| age > SHORT_WHILE));

        if is_old {
            match fs::remove_file(mark.path()) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        fs::File,
        process,
        time::{Duration, SystemTime},
    };

    use vde_work::Question;

    use super::{Mark, SHORT_WHILE, Source};
    use crate::{
        caller::{Process, Tool},
        memory::Entry,
    };

    fn entry(key: &str) -> Entry {
        let question = Question::Passphrase {
            key: key.to_owned(),
        };

        Entry::of(&question, Tool::Ssh, None).unwrap()
    }

    #[test]
    fn what_a_process_was_answered_is_known_for_a_short_while_and_for_it_alone() {
        let folder = env::temp_dir().join(format!("vde-askpass-asked-{}", process::id()));

        fs::create_dir_all(&folder).unwrap();

        let one = Process { id: 7, began: 1000 };
        let later = Process { id: 7, began: 2000 };
        let first = Mark::by(&folder, one, &entry("/keys/a")).unwrap();

        assert_eq!(first.before(), None);

        first.is_answered_by(Source::Memory).unwrap();

        let again = Mark::by(&folder, one, &entry("/keys/a")).unwrap();
        let another_key = Mark::by(&folder, one, &entry("/keys/b")).unwrap();
        let another_process = Mark::by(&folder, later, &entry("/keys/a")).unwrap();

        assert_eq!(again.before(), Some(Source::Memory));
        assert_eq!(another_key.before(), None);
        assert_eq!(another_process.before(), None);

        let long_ago = SystemTime::now() - SHORT_WHILE - Duration::from_secs(1);

        File::options()
            .write(true)
            .open(&again.path)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();

        assert_eq!(
            Mark::by(&folder, one, &entry("/keys/a")).unwrap().before(),
            None
        );

        fs::remove_dir_all(folder).unwrap();
    }
}
