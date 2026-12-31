use std::{
    collections::VecDeque,
    fs::File,
    io,
    os::{
        fd::{AsFd, BorrowedFd, OwnedFd},
        unix::fs::FileExt,
    },
    sync::Arc,
    thread,
};

use parking_lot::Mutex;
use rustix::{
    event::{EventfdFlags, eventfd},
    io::{read, write},
};
use vde_color::{
    Described,
    icc::{Error as IccError, Profile, ReadError},
};
use wayland_protocols::wp::color_management::v1::server::wp_image_description_v1::{
    Cause, WpImageDescriptionV1,
};
use wayland_server::{Resource, backend::ClientId};

use super::{Shell, colours::Ready};

pub(super) const MOST_THREADS_READING: usize = 64;
pub(super) const MOST_PROFILES_WAITING_OF_A_CLIENT: usize = 64;

#[derive(Debug)]
pub(super) struct IccFile {
    pub(super) file: File,
    pub(super) offset: u64,
    pub(super) length: u64,
}

#[derive(Debug)]
pub(super) enum ProfileFailure {
    OperatingSystem(io::Error),
    Unsupported(IccError),
    ReaderGaveUp,
}

pub(super) type Outcome = Result<Described, ProfileFailure>;
pub(super) type Reads = Arc<dyn Fn(&IccFile) -> Outcome + Send + Sync>;
pub(super) type Work = Box<dyn FnOnce() + Send>;
pub(super) type Starts = Box<dyn Fn(Work) -> io::Result<()>>;

struct ReadProfile {
    job: u64,
    outcome: Outcome,
}

struct Report {
    job: u64,
    outcome: Option<Outcome>,
    completed: Arc<Mutex<Vec<ReadProfile>>>,
    wake: Arc<OwnedFd>,
}

impl Report {
    fn gives(mut self, outcome: Outcome) {
        self.outcome = Some(outcome);
    }
}

impl Drop for Report {
    fn drop(&mut self) {
        let outcome = self
            .outcome
            .take()
            .unwrap_or(Err(ProfileFailure::ReaderGaveUp));

        self.completed.lock().push(ReadProfile {
            job: self.job,
            outcome,
        });

        let _ = write(&*self.wake, &1u64.to_ne_bytes());
    }
}

struct Waiting {
    made: WpImageDescriptionV1,
    file: IccFile,
}

struct Line {
    client: ClientId,
    waiting: VecDeque<Waiting>,
}

struct Reading {
    job: u64,
    client: ClientId,
    made: WpImageDescriptionV1,
}

pub(super) struct ProfileReader {
    wake: Arc<OwnedFd>,
    completed: Arc<Mutex<Vec<ReadProfile>>>,
    reading: Vec<Reading>,
    lines: VecDeque<Line>,
    reads: Reads,
    starts: Starts,
    next_job: u64,
}

impl ProfileReader {
    fn new() -> io::Result<Self> {
        let wake = eventfd(0, EventfdFlags::NONBLOCK | EventfdFlags::CLOEXEC)?;

        Ok(Self {
            wake: Arc::new(wake),
            completed: Arc::new(Mutex::new(Vec::new())),
            reading: Vec::new(),
            lines: VecDeque::new(),
            reads: Arc::new(read_icc_file),
            starts: Box::new(start_a_thread),
            next_job: 0,
        })
    }

    fn is_idle(&self) -> bool {
        self.reading.is_empty() && self.lines.is_empty()
    }

    fn queue(&mut self, client: ClientId, made: WpImageDescriptionV1, file: IccFile) {
        let at = match self.lines.iter().position(|line| line.client == client) {
            Some(at) => at,

            None => {
                self.lines.push_back(Line {
                    client,
                    waiting: VecDeque::new(),
                });
                self.lines.len() - 1
            }
        };
        let waiting = &mut self.lines[at].waiting;

        if waiting.len() >= MOST_PROFILES_WAITING_OF_A_CLIENT {
            made.failed(
                Cause::OperatingSystem,
                "too many profiles wait to be read".to_owned(),
            );
            return;
        }

        waiting.push_back(Waiting { made, file });
        self.start_what_can_be();
    }

    fn start_what_can_be(&mut self) {
        while self.reading.len() < MOST_THREADS_READING {
            let Some(at) = self
                .lines
                .iter()
                .position(|line| self.reading.iter().all(|busy| busy.client != line.client))
            else {
                return;
            };
            let line = &mut self.lines[at];
            let client = line.client.clone();
            let next = line.waiting.pop_front();

            if line.waiting.is_empty() {
                self.lines.remove(at);
            }

            if let Some(next) = next {
                self.start(client, next);
            }
        }
    }

    fn start(&mut self, client: ClientId, Waiting { made, file }: Waiting) {
        let job = self.next_job;

        self.next_job += 1;

        let reads = Arc::clone(&self.reads);
        let report = Report {
            job,
            outcome: None,
            completed: Arc::clone(&self.completed),
            wake: Arc::clone(&self.wake),
        };

        let work: Work = Box::new(move || report.gives(reads(&file)));

        match (self.starts)(work) {
            Ok(()) => self.reading.push(Reading { job, client, made }),

            Err(error) => {
                self.completed.lock().retain(|done| done.job != job);
                made.failed(Cause::OperatingSystem, error.to_string());
            }
        }
    }

    fn take_what_was_read(&mut self) -> Vec<(WpImageDescriptionV1, Outcome)> {
        let mut drained = [0u8; 8];

        let _ = read(&*self.wake, &mut drained);

        let done: Vec<ReadProfile> = self.completed.lock().drain(..).collect();

        done.into_iter()
            .filter_map(|ReadProfile { job, outcome }| {
                let at = self.reading.iter().position(|busy| busy.job == job)?;
                let Reading { client, made, .. } = self.reading.swap_remove(at);

                self.sends_to_the_back(&client);
                made.is_alive().then_some((made, outcome))
            })
            .collect()
    }

    fn sends_to_the_back(&mut self, client: &ClientId) {
        let Some(at) = self.lines.iter().position(|line| line.client == *client) else {
            return;
        };

        if let Some(line) = self.lines.remove(at) {
            self.lines.push_back(line);
        }
    }

    fn forget(&mut self, gone: &WpImageDescriptionV1) {
        for line in &mut self.lines {
            line.waiting.retain(|waiting| waiting.made != *gone);
        }

        self.lines.retain(|line| !line.waiting.is_empty());
    }
}

impl Shell {
    pub fn profiles_ready(&self) -> Option<BorrowedFd<'_>> {
        self.profile_reader
            .as_ref()
            .filter(|reader| !reader.is_idle())
            .map(|reader| reader.wake.as_fd())
    }

    pub(super) fn read_profile(
        &mut self,
        client: ClientId,
        made: WpImageDescriptionV1,
        file: IccFile,
    ) {
        match self.profile_reader() {
            Ok(reader) => reader.queue(client, made, file),
            Err(error) => made.failed(Cause::OperatingSystem, error.to_string()),
        }
    }

    pub(super) fn forget_profile(&mut self, gone: &WpImageDescriptionV1) {
        if let Some(reader) = &mut self.profile_reader {
            reader.forget(gone);
        }
    }

    pub(super) fn deliver_read_profiles(&mut self) {
        let Some(reader) = &mut self.profile_reader else {
            return;
        };

        for (made, outcome) in reader.take_what_was_read() {
            match outcome {
                Ok(described) => {
                    if let Some(slot) = made.data::<Ready>() {
                        slot.describe(described);
                    }

                    let number = self.next_number();

                    Ready::tell(&made, number);
                }

                Err(ProfileFailure::OperatingSystem(error)) => {
                    made.failed(Cause::OperatingSystem, error.to_string());
                }

                Err(ProfileFailure::Unsupported(error)) => {
                    made.failed(Cause::Unsupported, error.to_string());
                }

                Err(ProfileFailure::ReaderGaveUp) => {
                    made.failed(
                        Cause::OperatingSystem,
                        "the profile reader gave up".to_owned(),
                    );
                }
            }
        }

        if let Some(reader) = &mut self.profile_reader {
            reader.start_what_can_be();
        }
    }

    fn profile_reader(&mut self) -> io::Result<&mut ProfileReader> {
        let reader = match self.profile_reader.take() {
            Some(reader) => reader,
            None => ProfileReader::new()?,
        };

        Ok(self.profile_reader.insert(reader))
    }
}

#[cfg(test)]
impl Shell {
    pub(super) fn reads_profiles_with(&mut self, reads: Reads, starts: Starts) {
        let reader = self.profile_reader().expect("an eventfd");

        reader.reads = reads;
        reader.starts = starts;
    }

    pub(super) fn profiles_read_and_waiting(&self) -> (usize, usize) {
        self.profile_reader.as_ref().map_or((0, 0), |reader| {
            (
                reader.reading.len(),
                reader.lines.iter().map(|line| line.waiting.len()).sum(),
            )
        })
    }
}

pub(super) fn start_a_thread(work: Work) -> io::Result<()> {
    thread::Builder::new()
        .name("icc profile".to_owned())
        .spawn(work)
        .map(drop)
}

pub(super) fn read_icc_file(icc: &IccFile) -> Outcome {
    let profile = Profile::read_from(icc.length, |at, into| {
        let place = icc
            .offset
            .checked_add(at)
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;

        icc.file.read_exact_at(into, place)
    })
    .map_err(|error| match error {
        ReadError::Io(source) => ProfileFailure::OperatingSystem(source),
        ReadError::Profile(source) => ProfileFailure::Unsupported(source),
    })?;

    profile.described().map_err(ProfileFailure::Unsupported)
}
