use std::os::fd::{AsFd, BorrowedFd};

use jiff::tz::{TimeZone, reset_system_time_zone_cache};
use vde_config::{Result, Watch};

#[derive(Debug)]
pub struct ZoneWatch {
    watch: Watch,
    known: TimeZone,
}

impl AsFd for ZoneWatch {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.watch.as_fd()
    }
}

impl ZoneWatch {
    pub fn new() -> Result<Self> {
        const WHERE_IT_IS_SAID: &str = "/etc/localtime";

        Ok(Self {
            watch: Watch::over(WHERE_IT_IS_SAID.into())?,
            known: TimeZone::system(),
        })
    }

    pub fn is_another_now(&mut self) -> Result<bool> {
        if !self.watch.look()? {
            return Ok(false);
        }

        reset_system_time_zone_cache();

        let now = TimeZone::system();

        Ok(std::mem::replace(&mut self.known, now.clone()) != now)
    }
}

#[cfg(test)]
mod tests {
    use super::ZoneWatch;

    #[test]
    fn a_zone_that_nobody_changed_is_no_other() {
        let mut watch = ZoneWatch::new().unwrap();

        assert!(!watch.is_another_now().unwrap());
    }
}
