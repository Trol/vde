use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread::{self, JoinHandle},
    time::Duration,
};

#[derive(Debug)]
pub struct Resting<T> {
    keeps: Option<Sender<T>>,
    writer: Option<JoinHandle<()>>,
}

impl<T: Send + 'static> Resting<T> {
    pub fn after(rest: Duration, write: impl FnMut(Vec<T>) + Send + 'static) -> Self {
        let (keeps, kept) = channel();
        let writer = thread::spawn(move || write_once_at_rest(&kept, rest, write));

        Self {
            keeps: Some(keeps),
            writer: Some(writer),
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
