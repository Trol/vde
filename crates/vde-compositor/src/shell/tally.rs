use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

use wayland_server::Resource;

use super::{
    Shell,
    sandbox::{Guest, Visitor},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counts {
    Surfaces,
    Files,
}

#[derive(Debug)]
pub struct Tally {
    surfaces: AtomicU32,
    files: AtomicU32,
    most_surfaces: u32,
    most_files: u32,
}

#[derive(Debug)]
pub struct Counted {
    tally: Arc<Tally>,
    counts: Counts,
}

impl Tally {
    pub const fn up_to(most_surfaces: u32, most_files: u32) -> Self {
        Self {
            surfaces: AtomicU32::new(0),
            files: AtomicU32::new(0),
            most_surfaces,
            most_files,
        }
    }

    pub const fn of(guest: Guest) -> Self {
        const SURFACES: u32 = 4096;
        const FILES: u32 = 4096;
        const PROGRAMS_OF_THE_X_SERVER: u32 = 8;

        match guest {
            Guest::X11 => Self::up_to(
                SURFACES * PROGRAMS_OF_THE_X_SERVER,
                FILES * PROGRAMS_OF_THE_X_SERVER,
            ),

            Guest::Part | Guest::Helper | Guest::Program | Guest::Sandboxed => {
                Self::up_to(SURFACES, FILES)
            }
        }
    }

    const fn known(&self, counts: Counts) -> (&AtomicU32, u32) {
        match counts {
            Counts::Surfaces => (&self.surfaces, self.most_surfaces),
            Counts::Files => (&self.files, self.most_files),
        }
    }

    fn is_too_much(&self, counts: Counts) -> bool {
        let (held, most) = self.known(counts);

        held.load(Ordering::Relaxed) > most
    }
}

impl Counted {
    fn one(tally: &Arc<Tally>, counts: Counts) -> Self {
        tally.known(counts).0.fetch_add(1, Ordering::Relaxed);

        Self {
            tally: Arc::clone(tally),
            counts,
        }
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.tally
            .known(self.counts)
            .0
            .fetch_sub(1, Ordering::Relaxed);
    }
}

impl Shell {
    pub(super) fn count(&self, made: &impl Resource, counts: Counts) -> Option<Counted> {
        let client = made.client()?;

        let visitor = client.get_data::<Visitor>()?;
        let counted = Counted::one(&visitor.tally, counts);

        if visitor.tally.is_too_much(counts) {
            self.cut_off(made, "it holds more than a program may");
        }

        Some(counted)
    }

    pub(super) fn cut_off(&self, made: &impl Resource, why: &str) {
        const NO_MEMORY: u32 = 2;

        let client = made.client();
        let program = client
            .as_ref()
            .and_then(|client| client.get_data::<Visitor>())
            .and_then(|visitor| visitor.program.as_deref());

        tracing::warn!(
            program = program.unwrap_or("?"),
            why,
            "a program is cut off, as it would take from the others"
        );
        made.post_error(NO_MEMORY, why);
    }
}
