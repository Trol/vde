use std::{sync::Arc, thread};

use parking_lot::Mutex;
use vde_emoji::{Error, Lately, Tones};

#[derive(Clone, Debug, Default)]
pub struct Remembered {
    lately: Arc<Mutex<Lately>>,
    writes: Arc<Mutex<()>>,
    is_kept: bool,
}

impl Remembered {
    pub fn of_the_person() -> Self {
        let lately = Lately::load().unwrap_or_else(|error| {
            tell_of(&error);
            Lately::default()
        });

        Self {
            lately: Arc::new(Mutex::new(lately)),
            is_kept: true,
            ..Self::default()
        }
    }

    pub fn now(&self) -> Lately {
        self.lately.lock().clone()
    }

    pub fn uses(&self, texts: &[&str]) {
        self.changes(|lately| texts.iter().for_each(|text| lately.add(text)));
    }

    pub fn wears(&self, text: &str, tones: Option<Tones>, is_for_every: bool) {
        self.changes(|lately| {
            if is_for_every {
                lately.wear_on_every(tones);
            } else {
                lately.wear(text, tones);
            }
        });
    }

    fn changes(&self, change: impl FnOnce(&mut Lately)) {
        change(&mut self.lately.lock());

        if !self.is_kept {
            return;
        }

        let (lately, writes) = (Arc::clone(&self.lately), Arc::clone(&self.writes));

        thread::spawn(move || {
            let _one_at_a_time = writes.lock();
            let now = lately.lock().clone();

            if let Err(error) = now.save() {
                tell_of(&error);
            }
        });
    }
}

fn tell_of(error: &Error) {
    eprintln!("vde-clipboard: which emoji were used lately is not remembered: {error}");
}
