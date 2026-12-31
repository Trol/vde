use std::{
    fs::File,
    os::unix::fs::FileExt,
    time::{Duration, Instant},
};

use rustix::fs::OFlags;
use zbus::{Connection, block_on};

use crate::{
    disk::Disk,
    error::{Error, Result},
    objects::device_opened,
};

const ALIGNED: usize = 4096;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Speed {
    pub reads: Vec<Read>,
    pub answers_after: Option<Duration>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Read {
    pub at: f32,
    pub bytes_a_second: f64,
}

struct Aligned {
    bytes: Vec<u8>,
    start: usize,
}

impl Speed {
    pub fn reads_at(&self) -> Option<f64> {
        let sum: f64 = self.reads.iter().map(|read| read.bytes_a_second).sum();

        (!self.reads.is_empty()).then_some(sum / self.reads.len() as f64)
    }
}

impl Aligned {
    fn of(size: usize) -> Self {
        let bytes = vec![0; size + ALIGNED];

        Self {
            start: bytes.as_ptr().align_offset(ALIGNED),
            bytes,
        }
    }

    fn part(&mut self, size: usize) -> &mut [u8] {
        &mut self.bytes[self.start..self.start + size]
    }
}

impl Disk {
    pub fn measure(&self, told: &dyn Fn(&Speed) -> bool) -> Result<Speed> {
        let bus = block_on(Connection::system())?;
        let device = device_opened(&bus, &self.block, "r", OFlags::DIRECT)?;

        measured(&device, self.size, told).map_err(|source| Error::Read {
            path: self.device.clone(),
            source,
        })
    }
}

fn measured(device: &File, size: u64, told: &dyn Fn(&Speed) -> bool) -> std::io::Result<Speed> {
    const SPOTS: u64 = 100;
    const A_SPOT: usize = 8 << 20;
    const LONGEST: Duration = Duration::from_secs(12);

    let mut held = Aligned::of(A_SPOT);

    let mut speed = Speed {
        answers_after: Some(answers_after(device, size, &mut held)?),
        ..Speed::default()
    };

    let begun = Instant::now();
    let a_spot = aligned(size).min(A_SPOT as u64) as usize;
    let last = size.saturating_sub(a_spot as u64);
    let mut spot = 0;

    while spot < SPOTS && a_spot > 0 {
        let at = aligned(last / (SPOTS - 1) * spot);
        let reads = Instant::now();

        device.read_exact_at(held.part(a_spot), at)?;

        let took = reads.elapsed().max(Duration::from_nanos(1));

        speed.reads.push(Read {
            at: spot as f32 / (SPOTS - 1) as f32,
            bytes_a_second: a_spot as f64 / took.as_secs_f64(),
        });

        if !told(&speed) {
            return Ok(speed);
        }

        spot += steps_for(begun.elapsed(), spot + 1, SPOTS, LONGEST);
    }

    Ok(speed)
}

fn steps_for(gone: Duration, done: u64, of: u64, longest: Duration) -> u64 {
    let left = longest.saturating_sub(gone).as_secs_f64();
    let takes = gone.as_secs_f64() / done as f64;

    let fits = (left / takes.max(f64::EPSILON)).max(1.0);

    (((of - done.min(of)) as f64 / fits).ceil() as u64).max(1)
}

fn answers_after(device: &File, size: u64, held: &mut Aligned) -> std::io::Result<Duration> {
    const TIMES: u32 = 100;
    const STEP: u64 = 0x9e37_79b9_7f4a_7c15;

    let spots = (size / ALIGNED as u64).max(1);
    let mut spot = 0_u64;
    let begun = Instant::now();

    for _ in 0..TIMES {
        spot = spot.wrapping_add(STEP);
        device.read_exact_at(held.part(ALIGNED), spot % spots * ALIGNED as u64)?;
    }

    Ok(begun.elapsed() / TIMES)
}

const fn aligned(at: u64) -> u64 {
    at / ALIGNED as u64 * ALIGNED as u64
}
