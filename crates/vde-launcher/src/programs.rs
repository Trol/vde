use std::{
    iter,
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

use parking_lot::Mutex;
use vde_programs::Entry;

type Told = Box<dyn FnOnce(Arc<Vec<Entry>>) + Send>;
type Known = Arc<Mutex<Arc<Vec<Entry>>>>;

#[derive(Clone)]
pub struct Programs {
    known: Known,
    asks: Sender<Told>,
}

impl Programs {
    pub fn read_by(read: impl Fn() -> Vec<Entry> + Send + 'static) -> Self {
        let (asks, asked) = channel();
        let known = Known::default();
        let filled = Arc::clone(&known);

        thread::spawn(move || read_when_asked(&asked, &filled, read));

        Self { known, asks }
    }

    pub fn known(&self) -> Arc<Vec<Entry>> {
        Arc::clone(&self.known.lock())
    }

    pub fn read_anew(&self, told: impl FnOnce(Arc<Vec<Entry>>) + Send + 'static) {
        let _ = self.asks.send(Box::new(told));
    }
}

fn read_when_asked(asked: &Receiver<Told>, known: &Known, read: impl Fn() -> Vec<Entry>) {
    while let Ok(first) = asked.recv() {
        let waiting: Vec<Told> = iter::once(first).chain(asked.try_iter()).collect();
        let now = Arc::new(read());

        *known.lock() = Arc::clone(&now);

        for told in waiting {
            told(Arc::clone(&now));
        }
    }
}
