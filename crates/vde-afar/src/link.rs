use std::sync::Arc;

use parking_lot::Mutex;
use rustix::io::Errno;
use vde_shares::Unreached;

use crate::sftp::{Answer, Sftp};

pub trait Dials: Send + Sync + 'static {
    fn dials(&self) -> Result<Sftp, Unreached>;
}

struct Now {
    sftp: Arc<Sftp>,
    is_given_up: bool,
}

pub struct Link {
    now: Mutex<Now>,
    dials: Box<dyn Dials>,
}

impl Link {
    pub fn new(sftp: Sftp, dials: impl Dials) -> Self {
        Self {
            now: Mutex::new(Now {
                sftp: Arc::new(sftp),
                is_given_up: false,
            }),
            dials: Box::new(dials),
        }
    }

    pub fn hangs_up(&self) {
        if let Some(now) = self.now.try_lock() {
            now.sftp.cut();
        }
    }

    pub fn sftp(&self) -> Answer<Arc<Sftp>> {
        let mut now = self.now.lock();

        if !now.sftp.is_cut() {
            return Ok(Arc::clone(&now.sftp));
        }

        if now.is_given_up {
            return Err(Errno::NOTCONN);
        }

        match self.dials.dials() {
            Ok(sftp) => {
                now.sftp = Arc::new(sftp);
                Ok(Arc::clone(&now.sftp))
            }

            Err(why) => {
                eprintln!("vde-afar: the line is not made again by itself: {why}");
                now.is_given_up = true;
                Err(Errno::NOTCONN)
            }
        }
    }
}
