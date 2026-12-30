mod checker;
mod error;
mod words;

use std::{
    process::{self, ExitCode},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread,
    time::Duration,
};

use jiff::ZonedDateTime;
use parking_lot::Mutex;
use rustix::process::{DumpableBehavior, set_dumpable_behavior};
use vde_core::{Chord, Key, Modifiers, Rgb, Secret};
use vde_dates::Dates;
use vde_scenery::Scenery;
use vde_status::{Clock, Guard, Guarded, Held};
use vde_toolkit::{
    App, Command, Desk, Element, Place, SecretTyping, Text, Tone,
    config::Settings,
    theme::Appearance,
    wayland::{Gate, Gated, Latch},
    widgets::{Icon, Rect, Size, Sketch},
};
use vde_words::common;

use crate::{
    checker::Checker,
    error::{Error, Result},
};

#[derive(Clone)]
struct Way {
    checker: Checker,
    unlocks: Arc<dyn Fn() + Send + Sync>,
    is_open: Arc<AtomicBool>,
    is_being_checked: Arc<AtomicBool>,
    wrong: Arc<AtomicU32>,
}

struct Lock {
    screen: Option<String>,
    scenery: Scenery,
    way: Way,
    now: ZonedDateTime,
    dates: Dates,
    typed: Secret,
    answer: Answer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Answer {
    Awaited,
    Checked,
    Wrong,
    Unasked,
}

#[derive(Clone, Debug)]
enum Message {
    Ready,
    Told(ZonedDateTime),
    Typed(Secret),
    Try,
    Tried(Answer),
    Clear,
}

impl Lock {
    fn new(way: Way, screen: Option<String>) -> Self {
        Self {
            screen,
            scenery: Scenery::default(),
            way,
            now: ZonedDateTime::now(),
            dates: Dates::default(),
            typed: Secret::default(),
            answer: Answer::Awaited,
        }
    }

    fn try_it(&mut self, desk: &Desk<Message>) {
        if self.way.is_being_checked.swap(true, Ordering::AcqRel) {
            return;
        }

        let typed = std::mem::take(&mut self.typed);
        let (way, post) = (self.way.clone(), desk.post());
        let waits = waits_after(self.way.wrong.load(Ordering::Acquire));

        self.answer = Answer::Checked;
        thread::spawn(move || {
            let checked = way.checker.is_right(&typed);

            drop(typed);

            let answer = match checked {
                Ok(true) => {
                    way.is_open.store(true, Ordering::Release);
                    (way.unlocks)();
                    return true;
                }

                Ok(false) => {
                    way.wrong.fetch_add(1, Ordering::AcqRel);
                    Answer::Wrong
                }

                Err(error) => {
                    eprintln!("vde-lock: {error}");
                    Answer::Unasked
                }
            };

            thread::sleep(waits);
            way.is_being_checked.store(false, Ordering::Release);
            post.send(Message::Tried(answer))
        });
    }
}

fn waits_after(wrong: u32) -> Duration {
    const FIRST: Duration = Duration::from_millis(500);
    const LONGEST: Duration = Duration::from_secs(15);

    FIRST
        .saturating_mul(2_u32.saturating_pow(wrong))
        .min(LONGEST)
}

impl App for Lock {
    type Message = Message;

    fn title(&self) -> String {
        common::lock().to_owned()
    }

    fn place(&self) -> Place {
        Place::Lock
    }

    fn begin(&mut self, desk: &mut Desk<Message>) {
        let post = desk.post();

        if let Ok(clock) = Clock::new() {
            clock.tell_every_minute(move |now| post.send(Message::Told(now)));
        }
    }

    fn settled(&mut self, settings: &Settings, desk: &mut Desk<Message>) {
        let post = desk.post();
        let wall = settings.wallpaper.for_screen(self.screen.as_deref());

        self.dates = Dates::of_the_person(settings.time.hours);
        self.scenery.show(&wall, move || post.send(Message::Ready));
    }

    fn appearance(&self) -> Option<Appearance> {
        Some(Appearance::Dark)
    }

    fn draw_what_is_behind(&self, whole: Rect, on: &mut Sketch<'_>) {
        const BLACK: Rgb = Rgb::new(0, 0, 0);
        const DIM: f32 = 0.4;

        self.scenery.draw(whole, on);
        on.faded(whole, BLACK, DIM, 0.0);
    }

    fn view(&self) -> Element<Message> {
        let is_checked = self.answer == Answer::Checked;
        let said = match &self.answer {
            Answer::Awaited => Element::toned(" ", Tone::Faint),
            Answer::Checked => Element::toned(words::a_moment(), Tone::Faint),
            Answer::Wrong => Element::toned(words::that_was_not_it(), Tone::Danger),
            Answer::Unasked => Element::prose(words::not_asked(), Tone::Danger),
        };
        let password = Element::Pill(SecretTyping {
            key: "password".to_owned(),
            text: self.typed.clone(),
            unless_typed: words::password().to_owned(),
            icon: None,
            takes_the_keys: true,
            is_wide: true,
            is_hidden: true,
            typed: Rc::new(Message::Typed),
            entered: (!is_checked).then_some(Message::Try),
        });
        let in_the_middle = |inner| Element::row(vec![Element::Spread, inner, Element::Spread]);

        Element::column(vec![
            Element::Spread,
            in_the_middle(Element::Text(Text {
                text: self.dates.time(self.now.time()),
                size: Size::Huge,
                ..Text::default()
            })),
            in_the_middle(Element::title(self.dates.date(self.now.date()))),
            Element::Spread,
            in_the_middle(Element::heading(self.way.checker.person.called.clone())),
            in_the_middle(password),
            in_the_middle(said),
            Element::Spread,
        ])
    }

    fn commands(&self) -> Vec<Command<Message>> {
        vec![
            Command::new(Icon::Close, words::clear(), Message::Clear)
                .on(Chord::new(Modifiers::NONE, Key::Escape)),
        ]
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Ready => {}
            Message::Told(now) => self.now = now,
            Message::Try => self.try_it(desk),
            Message::Clear => self.typed.clear(),

            Message::Typed(typed) => {
                self.typed = typed;

                if self.answer != Answer::Checked {
                    self.answer = Answer::Awaited;
                }
            }

            Message::Tried(answer) => self.answer = answer,
        }
    }
}

fn main() -> ExitCode {
    vde_toolkit::config::speak();
    vde_core::outcome("vde-lock", done())
}

fn done() -> Result<()> {
    if let Err(errno) = set_dumpable_behavior(DumpableBehavior::NotDumpable) {
        eprintln!("vde-lock: other programs may look into it: {errno}");
    }

    let checker = match Checker::found() {
        Ok(checker) => checker,

        Err(error) => {
            eprintln!("vde-lock: the session cannot be locked: {error}");

            loop {
                thread::park();
            }
        }
    };
    let mut gate = Gate::kept()?;
    let sleeps: Arc<Mutex<Option<Held>>> = Arc::default();

    let (latch, held) = (gate.latch(), Arc::clone(&sleeps));
    let is_locked = Arc::new(AtomicBool::new(false));
    let is_covered = Arc::clone(&is_locked);

    Guard::watched(move |guarded| {
        if let Guarded::FallsAsleep(sleep) = guarded
            && !is_covered.load(Ordering::Acquire)
        {
            *held.lock() = Some(sleep);
        }

        latch.locks();
        true
    });

    loop {
        for gated in gate.wait()? {
            match gated {
                Gated::IsLocked => open_the_lock(checker.clone(), gate.latch(), &is_locked),

                Gated::IsCovered => {
                    is_locked.store(true, Ordering::Release);
                    sleeps.lock().take();
                    Guard::is_locked(true);
                }
            }
        }
    }
}

fn open_the_lock(checker: Checker, latch: Latch, is_locked: &Arc<AtomicBool>) {
    let is_locked = Arc::clone(is_locked);
    let way = Way {
        checker,
        unlocks: Arc::new(move || latch.unlocks()),
        is_open: Arc::default(),
        is_being_checked: Arc::default(),
        wrong: Arc::default(),
    };

    thread::spawn(move || {
        let is_open = Arc::clone(&way.is_open);
        let shown =
            vde_toolkit::run_on_each_named_screen(move |screen| Lock::new(way.clone(), screen))
                .map_err(Error::from)
                .and_then(|()| {
                    is_open
                        .load(Ordering::Acquire)
                        .then_some(())
                        .ok_or(Error::Closed)
                });

        if let Err(error) = shown {
            let _ = vde_core::outcome("vde-lock", Err(error));

            process::exit(1);
        }

        is_locked.store(false, Ordering::Release);
        Guard::is_locked(false);
    });
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        path::PathBuf,
        process,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        thread,
        time::Duration,
    };

    use vde_core::Secret;
    use vde_toolkit::{App, Desk};

    use super::{Lock, Message, Way, waits_after};
    use crate::checker::{Checker, Person};

    fn test_way(name: &str, script: &str) -> (Way, Arc<AtomicBool>, PathBuf) {
        let folder = std::env::temp_dir().join(format!("vde-lock-app-{name}-{}", process::id()));
        let program = folder.join("checker");

        fs::create_dir_all(&folder).unwrap();
        fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();

        let unlocked = Arc::new(AtomicBool::new(false));
        let opens = Arc::clone(&unlocked);
        let way = Way {
            checker: Checker::with(
                program,
                Person {
                    name: "someone".to_owned(),
                    called: "Some One".to_owned(),
                },
            ),
            unlocks: Arc::new(move || opens.store(true, Ordering::Release)),
            is_open: Arc::default(),
            is_being_checked: Arc::default(),
            wrong: Arc::default(),
        };

        (way, unlocked, folder)
    }

    #[test]
    fn guessing_gets_slower_and_never_endless() {
        assert_eq!(waits_after(0), Duration::from_millis(500));
        assert_eq!(waits_after(2), Duration::from_secs(2));
        assert_eq!(waits_after(5), Duration::from_secs(15));
        assert_eq!(waits_after(500), Duration::from_secs(15));
    }

    #[test]
    fn debug_of_a_lock_message_says_nothing_of_the_password() {
        let message = Message::Typed(Secret::of("hunter2"));
        let shown = format!("{message:?}");

        assert!(!shown.contains("hunter2"));
        assert!(!shown.contains('7'));
    }

    #[test]
    fn the_lock_drops_its_password_on_right_wrong_clear_and_locking_anew() {
        let (way, unlocked, folder) = test_way("paths", r#"[ "$(tr -d '\0')" = "open" ]"#);
        let mut lock = Lock::new(way.clone(), None);
        let mut desk = Desk::default();

        lock.update(Message::Typed(Secret::of("cleared")), &mut desk);
        lock.update(Message::Clear, &mut desk);

        assert!(lock.typed.is_empty());

        lock.update(Message::Typed(Secret::of("wrong")), &mut desk);
        lock.update(Message::Try, &mut desk);

        assert!(lock.typed.is_empty());

        for _ in 0..40 {
            if !way.is_being_checked.load(Ordering::Acquire) {
                break;
            }

            thread::sleep(Duration::from_millis(25));
        }

        assert!(!unlocked.load(Ordering::Acquire));

        lock.update(Message::Typed(Secret::of("open")), &mut desk);
        lock.update(Message::Try, &mut desk);

        assert!(lock.typed.is_empty());

        for _ in 0..40 {
            if unlocked.load(Ordering::Acquire) {
                break;
            }

            thread::sleep(Duration::from_millis(25));
        }

        assert!(unlocked.load(Ordering::Acquire));

        let anew = Lock::new(way, None);

        assert!(anew.typed.is_empty());

        fs::remove_dir_all(folder).unwrap();
    }
}
