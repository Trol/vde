use std::{os::fd::OwnedFd, sync::Arc};

use parking_lot::Mutex;
use rustix::process::{Signal, pidfd_send_signal};

#[derive(Clone, Debug, Default)]
pub struct Call(Arc<Mutex<Called>>);

#[derive(Debug, Default)]
struct Called {
    is_off: bool,
    at: Option<OwnedFd>,
}

impl Call {
    pub fn off(&self) {
        let mut called = self.0.lock();

        called.is_off = true;

        if let Some(process) = &called.at {
            let _ = pidfd_send_signal(process, Signal::KILL);
        }
    }

    pub fn is_off(&self) -> bool {
        self.0.lock().is_off
    }

    pub(super) fn holds(&self, process: &OwnedFd) -> bool {
        let mut called = self.0.lock();

        if !called.is_off {
            called.at = process.try_clone().ok();
        }

        !called.is_off
    }

    pub(super) fn lets_go(&self) -> bool {
        let mut called = self.0.lock();

        called.at = None;
        called.is_off
    }
}
