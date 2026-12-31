use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use opus_pure::{Application, MAX_PACKET_BYTES, OpusEncoder};
use parking_lot::{Condvar, Mutex};
use vde_reel::Sound as Track;
use vde_status::Ear;

use crate::{
    error::Result,
    writer::{Said, Says},
};

const CHANNELS: usize = Ear::CHANNELS as usize;
const RATE: usize = Ear::RATE as usize;
const OF_A_PACKET: usize = RATE / 50;
const WAITS_FOR_LATE_ONES: usize = RATE * 3 / 20;

#[derive(Debug, Default)]
struct Kept {
    samples: VecDeque<f32>,
}

#[derive(Debug, Default)]
struct Desk {
    kept: Vec<Kept>,
    taken: usize,
    over: Option<usize>,
}

struct Shared {
    desk: Mutex<Desk>,
    ends: Condvar,
    is_over: AtomicBool,
}

pub struct Microphones {
    ears: Vec<Ear>,
    coder: OpusEncoder,
}

pub struct Sound {
    shared: Arc<Shared>,
    begun: Instant,
    codes: JoinHandle<()>,
}

impl Kept {
    fn hears(&mut self, samples: &[f32], now: usize, taken: usize) {
        let most = 2 * WAITS_FOR_LATE_ONES * CHANNELS;

        if self.samples.is_empty() {
            let began = now.saturating_sub(samples.len() / CHANNELS);

            self.samples
                .resize(began.saturating_sub(taken) * CHANNELS, 0.0);
        }

        self.samples.extend(samples);

        if self.samples.len() > most {
            let kept = WAITS_FOR_LATE_ONES * CHANNELS;

            self.samples.drain(..self.samples.len() - kept);
        }
    }
}

impl Desk {
    fn next(&mut self) -> Vec<f32> {
        let mut mixed = vec![0.0; OF_A_PACKET * CHANNELS];

        for kept in &mut self.kept {
            let there = kept.samples.len().min(mixed.len());

            for (into, sample) in mixed.iter_mut().zip(kept.samples.drain(..there)) {
                *into += sample;
            }
        }

        for sample in &mut mixed {
            *sample = sample.clamp(-1.0, 1.0);
        }

        self.taken += OF_A_PACKET;
        mixed
    }
}

impl Microphones {
    pub fn of(ears: Vec<Ear>) -> Result<Option<Self>> {
        const BITS_A_SECOND: i32 = 160_000;

        if ears.is_empty() {
            return Ok(None);
        }

        let mut coder = OpusEncoder::new(Ear::RATE.cast_signed(), CHANNELS, Application::Audio)?;

        coder.bitrate_bps = BITS_A_SECOND;
        Ok(Some(Self { ears, coder }))
    }

    pub fn track(&self) -> Track {
        Track {
            channels: Ear::CHANNELS,
            skipped_at_first: self.coder.lookahead() as u16,
        }
    }

    pub fn begin(self, begun: Instant, says: Says) -> Sound {
        let shared = Arc::new(Shared {
            desk: Mutex::new(Desk {
                kept: self.ears.iter().map(|_| Kept::default()).collect(),
                ..Desk::default()
            }),
            ends: Condvar::new(),
            is_over: AtomicBool::new(false),
        });

        for (place, ear) in self.ears.into_iter().enumerate() {
            let shared = Arc::clone(&shared);

            thread::spawn(move || {
                let heard = ear.listens(|samples| {
                    if !samples.is_empty() {
                        let mut desk = shared.desk.lock();

                        let taken = desk.taken;

                        desk.kept[place].hears(samples, samples_in(begun.elapsed()), taken);
                    }

                    !shared.is_over.load(Ordering::Relaxed)
                });

                if let Err(error) = heard {
                    eprintln!("vde-film: {ear:?} is not heard: {error}");
                }
            });
        }

        let (coder, of_the_coder) = (self.coder, Arc::clone(&shared));

        Sound {
            codes: thread::spawn(move || code(coder, &of_the_coder, begun, &says)),
            shared,
            begun,
        }
    }
}

impl Sound {
    pub fn ends(self, now: Instant) {
        self.shared.is_over.store(true, Ordering::Relaxed);
        self.shared.desk.lock().over = Some(samples_in(now.duration_since(self.begun)));
        self.shared.ends.notify_all();

        let _ = self.codes.join();
    }
}

fn code(mut coder: OpusEncoder, shared: &Shared, begun: Instant, says: &Says) {
    let mut packet = vec![0; MAX_PACKET_BYTES];
    let mut desk = shared.desk.lock();

    loop {
        let end = desk.taken + OF_A_PACKET;

        match desk.over {
            Some(over) if desk.taken >= over => return,
            Some(_) => {}

            None => {
                let due = time_of(end + WAITS_FOR_LATE_ONES).saturating_sub(begun.elapsed());

                if !due.is_zero() {
                    shared.ends.wait_for(&mut desk, due);
                    continue;
                }
            }
        }

        let mixed = desk.next();

        parking_lot::MutexGuard::unlocked(&mut desk, || {
            let coded = coder.encode(&mixed, OF_A_PACKET, &mut packet);

            match coded {
                Ok(length) => {
                    let _ = says.send(Said::Sound {
                        coded: packet[..length].to_vec(),
                        samples: OF_A_PACKET as u32,
                    });
                }

                Err(error) => eprintln!("vde-film: a piece of the sound is lost: {error}"),
            }
        });
    }
}

const fn samples_in(time: Duration) -> usize {
    (time.as_micros() * RATE as u128 / 1_000_000) as usize
}

const fn time_of(samples: usize) -> Duration {
    Duration::from_micros(samples as u64 * 1_000_000 / RATE as u64)
}

#[cfg(test)]
mod tests {
    use super::{CHANNELS, Desk, Kept, OF_A_PACKET, WAITS_FOR_LATE_ONES};

    #[test]
    fn what_is_first_heard_late_lies_where_it_was_heard() {
        let mut kept = Kept::default();

        kept.hears(&[1.0; 20], 110, 0);

        assert_eq!(kept.samples.len(), 110 * CHANNELS);
        assert_eq!(kept.samples[199], 0.0);
        assert_eq!(kept.samples[200], 1.0);
    }

    #[test]
    fn two_that_are_heard_at_once_are_laid_over_each_other_and_never_too_loud() {
        let samples = [0.75; OF_A_PACKET * CHANNELS];
        let mut desk = Desk {
            kept: vec![Kept::default(), Kept::default()],
            ..Desk::default()
        };

        desk.kept[0].hears(&samples, OF_A_PACKET, 0);

        assert_eq!(desk.next()[7], 0.75);

        desk.kept[0].hears(&samples, 2 * OF_A_PACKET, OF_A_PACKET);
        desk.kept[1].hears(&samples, 2 * OF_A_PACKET, OF_A_PACKET);

        assert_eq!(desk.next()[7], 1.0);
        assert_eq!(desk.next()[7], 0.0);
        assert_eq!(desk.taken, 3 * OF_A_PACKET);
    }

    #[test]
    fn what_piles_up_after_a_stall_is_let_go_so_that_sound_and_picture_stay_together() {
        let mut kept = Kept::default();

        kept.hears(&vec![1.0; 3 * WAITS_FOR_LATE_ONES * CHANNELS], 0, 0);

        assert_eq!(kept.samples.len(), WAITS_FOR_LATE_ONES * CHANNELS);
    }
}
