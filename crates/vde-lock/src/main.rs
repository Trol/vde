mod checker;
mod error;

use std::{
    process::{self, ExitCode},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use jiff::ZonedDateTime;
use parking_lot::Mutex;
use vde_core::{Chord, Key, Modifiers, Rgb};
use vde_dates::Dates;
use vde_scenery::Scenery;
use vde_status::{Clock, Guard, Guarded, Held};
use vde_toolkit::{
    App, Button, Command, Desk, Element, Place, Text, Tone, Typing,
    config::Settings,
    theme::Appearance,
    wayland::{Gate, Gated, Latch},
    widgets::{Icon, Rect, Size, Sketch},
};

use crate::{
    checker::Checker,
    error::{Error, Result},
};

#[derive(Clone)]
struct Way {
    checker: Checker,
    latch: Latch,
    is_open: Arc<AtomicBool>,
}

struct Lock {
    scenery: Scenery,
    way: Way,
    now: ZonedDateTime,
    dates: Dates,
    typed: String,
    answer: Answer,
    wrong: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Answer {
    Awaited,
    Checked,
    Wrong,
    Unknown(String),
}

#[derive(Clone, Debug)]
enum Message {
    Ready,
    Told(ZonedDateTime),
    Typed(String),
    Try,
    Tried(Answer),
    Clear,
}

impl Lock {
    fn new(way: Way) -> Self {
        Self {
            scenery: Scenery::default(),
            way,
            now: ZonedDateTime::now(),
            dates: Dates::default(),
            typed: String::new(),
            answer: Answer::Awaited,
            wrong: 0,
        }
    }

    fn try_it(&mut self, desk: &Desk<Message>) {
        if self.answer == Answer::Checked {
            return;
        }

        let typed = std::mem::take(&mut self.typed);
        let (way, post) = (self.way.clone(), desk.post());
        let waits = waits_after(self.wrong);

        self.answer = Answer::Checked;
        thread::spawn(move || {
            let answer = match way.checker.is_right(&typed) {
                Ok(true) => {
                    way.is_open.store(true, Ordering::Release);
                    way.latch.unlocks();
                    return true;
                }
                Ok(false) => Answer::Wrong,
                Err(error) => Answer::Unknown(error.to_string()),
            };

            thread::sleep(waits);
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
        "Lock".to_owned()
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

        self.dates = Dates::of_the_person(settings.time.hours);
        self.scenery
            .show(settings.wallpaper.picture.as_deref(), move || {
                post.send(Message::Ready)
            });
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
        const WIDE: f32 = 340.0;

        let is_checked = self.answer == Answer::Checked;
        let tries = (!is_checked).then_some(Message::Try);
        let said = match &self.answer {
            Answer::Awaited => Element::toned(" ", Tone::Faint),
            Answer::Checked => Element::toned("A moment…", Tone::Faint),
            Answer::Wrong => Element::toned("That was not it", Tone::Danger),
            Answer::Unknown(why) => Element::prose(why.clone(), Tone::Danger),
        };
        let card = Element::card(Element::column(vec![
            Element::heading(self.way.checker.person.called.clone()),
            Element::Typing(Typing {
                key: "password".to_owned(),
                text: self.typed.clone(),
                unless_typed: "Password".to_owned(),
                icon: Some(Icon::Lock),
                takes_the_keys: true,
                is_wide: true,
                is_secret: true,
                selects: None,
                typed: Rc::new(Message::Typed),
                entered: tries.clone(),
            }),
            Element::row(vec![
                said,
                Element::Spread,
                Element::Button(Button {
                    text: "Unlock".to_owned(),
                    icon: None,
                    is_main: true,
                    means: tries,
                }),
            ]),
        ]));
        let in_the_middle = |inner| Element::row(vec![Element::Spread, inner, Element::Spread]);

        Element::column(vec![
            Element::Spread,
            in_the_middle(Element::Text(Text {
                text: self.dates.time(self.now.time()),
                size: Size::Huge,
                ..Text::default()
            })),
            in_the_middle(Element::title(self.dates.date(self.now.date()))),
            Element::title(" "),
            in_the_middle(Element::at_most(WIDE, card)),
            Element::Spread,
        ])
    }

    fn commands(&self) -> Vec<Command<Message>> {
        vec![
            Command::new(Icon::Close, "Clear", Message::Clear)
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

            Message::Tried(answer) => {
                self.wrong += u32::from(answer == Answer::Wrong);
                self.answer = answer;
            }
        }
    }
}

fn main() -> ExitCode {
    vde_core::outcome("vde-lock", done())
}

fn done() -> Result<()> {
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
        latch,
        is_open: Arc::default(),
    };

    thread::spawn(move || {
        let is_open = Arc::clone(&way.is_open);
        let shown = vde_toolkit::run_on_every_screen(move || Lock::new(way.clone()))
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
    use std::time::Duration;

    use super::waits_after;

    #[test]
    fn guessing_gets_slower_and_never_endless() {
        assert_eq!(waits_after(0), Duration::from_millis(500));
        assert_eq!(waits_after(2), Duration::from_secs(2));
        assert_eq!(waits_after(5), Duration::from_secs(15));
        assert_eq!(waits_after(500), Duration::from_secs(15));
    }
}
