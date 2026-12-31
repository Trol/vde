use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
    time::Duration,
};

use vde_pace::{Refresh, Spread, Summary, Tally, Underway};

const EVERY: Duration = Duration::from_secs(10);
const LINES_WAITING_AT_MOST: usize = 64;
const PATIENCE_AT_THE_END: Duration = Duration::from_secs(1);

const HEADER: &str = "seconds\tscreen\trefresh\tframes\tmissed\tanswered\
                      \tlatency_least\tlatency_middle\tlatency_95th\tlatency_most\
                      \tcost_least\tcost_middle\tcost_95th\tcost_most";

pub struct Measures {
    began: Duration,
    screens: BTreeMap<String, Tally>,
    lines: Option<SyncSender<String>>,
    written: Receiver<()>,
}

impl Measures {
    pub fn asked_for(named: Option<OsString>, now: Duration) -> Option<Self> {
        let named = named.filter(|named| !named.is_empty())?;

        Self::written_to(named.into(), now)
    }

    fn written_to(path: PathBuf, now: Duration) -> Option<Self> {
        let shown = path.clone();

        Self::writing(&shown, move || made_anew(&path), now)
            .inspect_err(|error| {
                tracing::warn!(
                    path = %shown.display(),
                    error = error as &dyn std::error::Error,
                    "nothing is measured"
                );
            })
            .ok()
    }

    fn writing<Sink: Write>(
        place: &Path,
        opened: impl FnOnce() -> io::Result<Sink> + Send + 'static,
        now: Duration,
    ) -> io::Result<Self> {
        let (lines, waiting) = mpsc::sync_channel::<String>(LINES_WAITING_AT_MOST);
        let (done, written) = mpsc::sync_channel(1);
        let place = place.to_owned();

        thread::Builder::new()
            .name("measures".to_owned())
            .spawn(move || {
                if let Err(error) = write(opened, &waiting) {
                    tracing::warn!(
                        path = %place.display(),
                        error = &error as &dyn std::error::Error,
                        "what is measured is not written"
                    );
                }

                let _ = done.send(());
            })?;

        Ok(Self {
            began: now,
            screens: BTreeMap::new(),
            lines: Some(lines),
            written,
        })
    }

    pub fn heard(&mut self, screen: &str, at: Duration, heard: Duration) {
        self.tally_of(screen).heard(at, heard);
    }

    pub fn was_drawn(&mut self, screen: &str, cost: Duration) {
        self.tally_of(screen).was_drawn_in(cost);
    }

    pub fn was_shown(&mut self, screen: &str, frame: Underway, at: Duration) {
        let tally = self.tally_of(screen);
        let summary = tally
            .since()
            .is_some_and(|since| at.saturating_sub(since) >= EVERY)
            .then(|| tally.summed())
            .flatten();

        tally.was_shown(frame, at);

        if let Some(summary) = summary {
            self.tell(screen, &summary);
        }
    }

    fn tally_of(&mut self, screen: &str) -> &mut Tally {
        self.screens.entry(screen.to_owned()).or_default()
    }

    fn tell(&self, screen: &str, summary: &Summary) {
        if let Some(lines) = &self.lines {
            let _ = lines.try_send(line(self.began, screen, summary));
        }
    }
}

impl Drop for Measures {
    fn drop(&mut self) {
        let mut screens = std::mem::take(&mut self.screens);

        for (screen, tally) in &mut screens {
            if let Some(summary) = tally.summed() {
                self.tell(screen, &summary);
            }
        }

        self.lines = None;

        if self.written.recv_timeout(PATIENCE_AT_THE_END).is_err() {
            tracing::warn!("the last of what was measured may be lost");
        }
    }
}

fn made_anew(path: &Path) -> io::Result<File> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        Ok(()) | Err(_) => {}
    }

    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

fn write<Sink: Write>(
    opened: impl FnOnce() -> io::Result<Sink>,
    lines: &Receiver<String>,
) -> io::Result<()> {
    let mut sink = opened()?;

    writeln!(sink, "{HEADER}")?;
    sink.flush()?;

    for line in lines {
        writeln!(sink, "{line}")?;
        sink.flush()?;
    }

    Ok(())
}

fn line(began: Duration, screen: &str, summary: &Summary) -> String {
    let Summary {
        last_shown,
        refresh,
        frames,
        missed,
        answered,
        latency,
        cost,
    } = summary;

    format!(
        "{:.3}\t{screen}\t{}\t{frames}\t{missed}\t{answered}\t{}\t{}",
        last_shown.saturating_sub(began).as_secs_f64(),
        hertz(*refresh),
        columns(*latency),
        columns(*cost),
    )
}

fn hertz(refresh: Refresh) -> String {
    let of = |period: Duration| 1.0 / period.as_secs_f64();

    match refresh {
        Refresh::Fixed { period } => format!("{:.2}", of(period)),

        Refresh::Variable { shortest, longest } => {
            format!("{:.2}-{:.2}", of(longest), of(shortest))
        }
    }
}

fn columns(spread: Option<Spread>) -> String {
    spread.map_or_else(
        || "-\t-\t-\t-".to_owned(),
        |spread| {
            [
                spread.least,
                spread.middle,
                spread.ninety_fifth,
                spread.most,
            ]
            .map(|time| time.as_micros().to_string())
            .join("\t")
        },
    )
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        io::{self, Write},
        os::unix::fs::PermissionsExt,
        path::{Path, PathBuf},
        process,
        sync::mpsc,
        time::{Duration, Instant},
    };

    use vde_pace::{Refresh, Underway};

    use super::{HEADER, LINES_WAITING_AT_MOST, Measures};

    const fn ms(count: u64) -> Duration {
        Duration::from_millis(count)
    }

    fn frame(began: u64) -> Underway {
        Underway {
            began: ms(began),
            beat: None,
            refresh: Refresh::Fixed { period: ms(10) },
        }
    }

    fn file(name: &str) -> PathBuf {
        env::temp_dir().join(format!("vde-measures-{}-{name}", process::id()))
    }

    fn lines_of(path: &PathBuf) -> Vec<String> {
        fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn the_file_is_made_anew_for_its_owner_alone_and_holds_a_header_and_a_line_for_each_screen() {
        let path = file("lines");

        fs::write(&path, "what was there before\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();

        let mut measures = Measures::written_to(path.clone(), ms(0)).unwrap();

        measures.heard("DP-1", ms(995), ms(996));
        measures.was_drawn("DP-1", ms(2));
        measures.was_shown("DP-1", frame(1000), ms(1010));
        measures.was_shown("HDMI-A-1", frame(2000), ms(2010));
        drop(measures);

        let lines = lines_of(&path);
        let mode = fs::metadata(&path).unwrap().permissions().mode();

        assert_eq!(
            lines,
            [
                HEADER,
                "1.010\tDP-1\t100.00\t1\t0\t1\t15000\t15000\t15000\t15000\t2000\t2000\t2000\t2000",
                "2.010\tHDMI-A-1\t100.00\t1\t0\t0\t-\t-\t-\t-\t-\t-\t-\t-",
            ]
        );
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(HEADER.split('\t').count(), lines[1].split('\t').count());

        fs::remove_file(path).unwrap();
    }

    #[test]
    fn each_screen_keeps_the_inputs_and_frames_of_its_own() {
        let path = file("apart");

        let mut measures = Measures::written_to(path.clone(), ms(0)).unwrap();

        measures.heard("DP-1", ms(10), ms(10));
        measures.heard("DP-2", ms(30), ms(30));
        measures.was_shown("DP-2", frame(40), ms(50));
        measures.was_shown("DP-1", frame(60), ms(70));
        drop(measures);

        let latencies: Vec<String> = lines_of(&path)[1..]
            .iter()
            .map(|line| line.split('\t').nth(7).unwrap().to_owned())
            .collect();

        assert_eq!(latencies, ["60000", "20000"]);

        fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_line_comes_with_the_first_frame_after_ten_seconds_and_the_rest_on_leaving() {
        let path = file("every");

        let mut measures = Measures::written_to(path.clone(), ms(0)).unwrap();

        measures.was_shown("DP-1", frame(0), ms(5));
        measures.was_shown("DP-1", frame(9000), ms(9005));
        measures.was_shown("DP-1", frame(60_000), ms(60_005));

        let until = Instant::now() + Duration::from_secs(10);

        while lines_of(&path).len() < 2 && Instant::now() < until {
            std::thread::sleep(ms(5));
        }

        assert_eq!(lines_of(&path).len(), 2);
        assert!(lines_of(&path)[1].starts_with("9.005\tDP-1\t100.00\t2\t"));

        drop(measures);

        assert!(lines_of(&path)[2].starts_with("60.005\tDP-1\t100.00\t1\t"));

        fs::remove_file(path).unwrap();
    }

    struct Stuck(mpsc::Receiver<()>);

    impl Write for Stuck {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let _ = self.0.recv();
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_writer_that_is_stuck_holds_nothing_up() {
        let (release, held) = mpsc::channel();

        let mut measures =
            Measures::writing(Path::new("stuck"), move || Ok(Stuck(held)), ms(0)).unwrap();
        let started = Instant::now();

        for window in 0..u64::try_from(LINES_WAITING_AT_MOST).unwrap() * 4 {
            let at = window * 10_000;

            measures.was_shown("DP-1", frame(at), ms(at));
        }

        assert!(started.elapsed() < Duration::from_secs(1));

        drop(measures);

        assert!(started.elapsed() < Duration::from_secs(5));

        drop(release);
    }

    #[test]
    fn nothing_is_measured_unless_a_file_is_named() {
        assert!(Measures::asked_for(None, ms(0)).is_none());
        assert!(Measures::asked_for(Some("".into()), ms(0)).is_none());

        let path = file("asked");

        assert!(Measures::asked_for(Some(path.clone().into()), ms(0)).is_some());
        assert!(lines_of(&path) == [HEADER]);

        fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_made_leaves_the_rest_as_it_was() {
        let path = file("no-such-folder").join("measures");

        let mut measures = Measures::written_to(path.clone(), ms(0)).unwrap();

        measures.was_shown("DP-1", frame(0), ms(5));
        drop(measures);

        assert!(!path.exists());
    }
}
