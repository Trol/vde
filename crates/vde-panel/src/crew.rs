use std::sync::Arc;

use parking_lot::Mutex;

type Tell<M> = Box<dyn Fn(M) + Send>;

struct Seated<M> {
    who: u64,
    screen: Option<String>,
    tell: Tell<M>,
}

struct Seats<M> {
    next: u64,
    all: Vec<Seated<M>>,
}

pub struct Crew<M> {
    seats: Arc<Mutex<Seats<M>>>,
}

pub struct Seat<M> {
    crew: Crew<M>,
    who: u64,
}

impl<M> Clone for Crew<M> {
    fn clone(&self) -> Self {
        Self {
            seats: Arc::clone(&self.seats),
        }
    }
}

impl<M> Default for Crew<M> {
    fn default() -> Self {
        Self {
            seats: Arc::new(Mutex::new(Seats {
                next: 0,
                all: Vec::new(),
            })),
        }
    }
}

impl<M> Crew<M> {
    pub fn joined(&self, screen: Option<String>, tell: impl Fn(M) + Send + 'static) -> Seat<M> {
        let mut seats = self.seats.lock();

        let who = seats.next;

        seats.next += 1;
        seats.all.push(Seated {
            who,
            screen,
            tell: Box::new(tell),
        });

        Seat {
            crew: self.clone(),
            who,
        }
    }

    pub fn tell_the_first(&self, message: M) {
        if let Some(seated) = self.seats.lock().all.first() {
            (seated.tell)(message);
        }
    }

    pub fn tell_all(&self, message: &M)
    where
        M: Clone,
    {
        for seated in &self.seats.lock().all {
            (seated.tell)(message.clone());
        }
    }

    pub fn tell_the_one_on(&self, screen: &str, message: M) {
        let seats = self.seats.lock();
        let is_there = |seated: &&Seated<M>| seated.screen.as_deref() == Some(screen);

        if let Some(seated) = seats.all.iter().find(is_there).or(seats.all.first()) {
            (seated.tell)(message);
        }
    }
}

impl<M> Seat<M> {
    pub fn is_the_first(&self) -> bool {
        self.crew
            .seats
            .lock()
            .all
            .first()
            .is_some_and(|seated| seated.who == self.who)
    }
}

impl<M> Drop for Seat<M> {
    fn drop(&mut self) {
        self.crew
            .seats
            .lock()
            .all
            .retain(|seated| seated.who != self.who);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::Crew;

    #[test]
    fn what_is_for_one_goes_to_the_one_on_the_screen_or_the_first_that_is_left() {
        let crew = Crew::default();
        let (says, said) = channel();
        let joined = |screen: &'static str| {
            let says = says.clone();

            crew.joined(Some(screen.to_owned()), move |message: u8| {
                says.send((screen, message)).unwrap();
            })
        };
        let (first, second) = (joined("DP-1"), joined("DP-2"));

        crew.tell_the_first(1);
        crew.tell_the_one_on("DP-2", 2);
        crew.tell_the_one_on("DP-9", 3);
        crew.tell_all(&6);

        assert!(first.is_the_first() && !second.is_the_first());

        drop(first);
        crew.tell_the_first(4);

        assert!(second.is_the_first());

        drop(second);
        crew.tell_the_first(5);

        assert_eq!(
            said.try_iter().collect::<Vec<_>>(),
            [
                ("DP-1", 1),
                ("DP-2", 2),
                ("DP-1", 3),
                ("DP-1", 6),
                ("DP-2", 6),
                ("DP-2", 4)
            ]
        );
    }
}
