use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Debug)]
pub struct Resting<T> {
    keeps: Option<Sender<T>>,
    writer: Option<JoinHandle<()>>,
}

impl<T: Send + 'static> Resting<T> {
    pub fn after(rest: Duration, write: impl FnMut(Vec<T>) + Send + 'static) -> Self {
        Self::written_by(move |kept| write_once_at_rest(&kept, rest, write))
    }

    pub fn paced(pace: Duration, write: impl FnMut(Vec<T>) + Send + 'static) -> Self {
        Self::written_by(move |kept| write_at_a_pace(&kept, pace, write))
    }

    fn written_by(writes: impl FnOnce(Receiver<T>) + Send + 'static) -> Self {
        let (keeps, kept) = channel();

        Self {
            keeps: Some(keeps),
            writer: Some(thread::spawn(move || writes(kept))),
        }
    }

    pub fn keep(&self, value: T) {
        if let Some(keeps) = &self.keeps {
            let _ = keeps.send(value);
        }
    }
}

impl<T> Drop for Resting<T> {
    fn drop(&mut self) {
        self.keeps = None;

        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

fn write_once_at_rest<T>(kept: &Receiver<T>, rest: Duration, mut write: impl FnMut(Vec<T>)) {
    while let Ok(first) = kept.recv() {
        let mut waiting = vec![first];

        while let Ok(next) = kept.recv_timeout(rest) {
            waiting.push(next);
        }

        write(waiting);
    }
}

fn write_at_a_pace<T>(kept: &Receiver<T>, pace: Duration, mut write: impl FnMut(Vec<T>)) {
    let mut waiting = Vec::new();

    loop {
        if waiting.is_empty() {
            let Ok(first) = kept.recv() else {
                return;
            };

            waiting.push(first);
        }

        let until = Instant::now() + pace;

        waiting.extend(kept.try_iter());
        write(std::mem::take(&mut waiting));

        while let Ok(next) = kept.recv_timeout(until.saturating_duration_since(Instant::now())) {
            waiting.push(next);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc::channel, time::Duration};

    use super::Resting;

    const LONG: Duration = Duration::from_secs(10);

    #[test]
    fn what_comes_in_quick_succession_is_written_together_once_it_rests() {
        let (written, was_written) = channel();
        let resting = Resting::after(Duration::from_millis(200), move |all| {
            let _ = written.send(all);
        });

        for step in 1..=3 {
            resting.keep(step);
        }

        assert_eq!(was_written.recv_timeout(LONG), Ok(vec![1, 2, 3]));
    }

    #[test]
    fn what_is_paced_is_written_at_once_and_what_follows_together_and_in_order() {
        let (written, was_written) = channel();
        let resting = Resting::paced(LONG / 50, move |all| {
            let _ = written.send(all);
        });

        resting.keep(1);

        assert_eq!(was_written.recv_timeout(LONG), Ok(vec![1]));

        for step in 2..=4 {
            resting.keep(step);
        }

        assert_eq!(was_written.recv_timeout(LONG), Ok(vec![2, 3, 4]));

        resting.keep(5);
        drop(resting);

        assert_eq!(was_written.try_iter().flatten().collect::<Vec<_>>(), [5]);
    }

    #[test]
    fn what_still_waits_is_written_at_once_when_it_is_let_go_of() {
        let (written, was_written) = channel();
        let resting = Resting::after(LONG * 60, move |all| {
            let _ = written.send(all);
        });

        resting.keep("last");
        drop(resting);

        assert_eq!(was_written.try_recv(), Ok(vec!["last"]));
    }
}
