use std::time::Duration;

const FIRST: Duration = Duration::from_secs(1);
const LAST: Duration = Duration::from_secs(60);

#[derive(Debug)]
pub struct Patience {
    next: Duration,
    last: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self::up_to(LAST)
    }
}

impl Patience {
    pub const fn up_to(last: Duration) -> Self {
        Self { next: FIRST, last }
    }

    pub fn waits(&mut self) -> Duration {
        let now = self.next;

        self.next = (now * 2).min(self.last);
        now
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::Patience;

    #[test]
    fn what_stays_away_is_asked_for_ever_less_often() {
        let mut patience = Patience::default();

        let waits: Vec<Duration> = (0..8).map(|_| patience.waits()).collect();

        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60].map(Duration::from_secs));
    }
}
