use std::{
    env,
    process::Command,
    sync::mpsc::{Receiver, RecvTimeoutError, channel},
    thread,
    time::{Duration, Instant},
};

use vde_status::{Brightness, Device, Said};
use vde_toolkit::{
    Post,
    wayland::{Knob, Knobs, windows_seen},
};

use crate::Message;

const WAITS: Duration = Duration::from_millis(400);
const BETWEEN: Duration = Duration::from_millis(60);

#[derive(Debug, Default)]
pub struct Turning {
    last: Option<(Knob, Instant)>,
}

impl Turning {
    pub fn turned(&mut self, knob: Knob) {
        self.last = Some((knob, Instant::now()));
    }

    pub fn told_of(&mut self, output: Option<&Device>, input: Option<&Device>) -> Option<Said> {
        const PATIENCE: Duration = Duration::from_millis(800);

        let (knob, _) = self.last.filter(|(_, at)| at.elapsed() < PATIENCE)?;

        match knob {
            Knob::Louder | Knob::Quieter | Knob::Silent => output.map(said_of_the_sound),
            Knob::Microphone => input.map(said_of_the_microphone),
            _ => None,
        }
    }
}

pub fn watch(post: &Post<Message>) {
    let post = post.clone();
    let (says, heard) = channel();

    thread::spawn(move || {
        let Ok(mut knobs) = Knobs::watched() else {
            return;
        };

        while let Ok(turned) = knobs.wait() {
            for turned in turned {
                if says.send(turned).is_err() {
                    return;
                }
            }
        }
    });
    thread::spawn(move || repeat(&heard, |knob| post.send(Message::Knob(knob))));
}

pub fn take_a_picture(what: &'static str) {
    const SHOT: &str = "vde-shot";

    thread::spawn(move || {
        let Ok(program) = env::current_exe().map(|program| program.with_file_name(SHOT)) else {
            return;
        };
        let seen = windows_seen().unwrap_or_default();
        let seen = seen
            .iter()
            .flat_map(|window| ["--sees".to_owned(), window.to_string()]);

        if let Ok(mut child) = Command::new(program).arg(what).args(seen).spawn() {
            let _ = child.wait();
        }
    });
}

pub fn brighten(by: f32, told: impl FnOnce(Said) + Send + 'static) {
    thread::spawn(move || {
        let Some(brightness) = Brightness::read().map(|brightness| brightness.raised(by)) else {
            return;
        };

        if brightness.put().is_ok() {
            told(Said {
                icon: "display-brightness",
                text: "Brightness".to_owned(),
                share: brightness.share(),
            });
        }
    });
}

fn repeat(heard: &Receiver<(Knob, bool)>, turn: impl Fn(Knob) -> bool) {
    let mut held: Option<(Knob, Duration)> = None;

    loop {
        let said = match held {
            Some((_, waits)) => heard.recv_timeout(waits),
            None => heard.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };

        let is_wanted = match said {
            Ok((knob, true)) => {
                held = repeats(knob).then_some((knob, WAITS));
                turn(knob)
            }

            Ok((knob, false)) => {
                held.take_if(|(known, _)| *known == knob);
                true
            }

            Err(RecvTimeoutError::Timeout) => held.as_mut().is_none_or(|(knob, waits)| {
                *waits = BETWEEN;
                turn(*knob)
            }),

            Err(RecvTimeoutError::Disconnected) => false,
        };

        if !is_wanted {
            return;
        }
    }
}

const fn repeats(knob: Knob) -> bool {
    matches!(
        knob,
        Knob::Louder | Knob::Quieter | Knob::Brighter | Knob::Darker
    )
}

fn said_of_the_sound(output: &Device) -> Said {
    let share = if output.is_muted { 0.0 } else { output.share };

    Said {
        icon: match share {
            ..=0.0 => "audio-volume-muted",
            ..0.5 => "audio-volume-low",
            _ => "audio-volume-high",
        },
        text: output.name.clone(),
        share,
    }
}

fn said_of_the_microphone(input: &Device) -> Said {
    Said {
        icon: if input.is_muted {
            "microphone-sensitivity-muted"
        } else {
            "microphone-sensitivity-high"
        },
        text: input.name.clone(),
        share: if input.is_muted { 0.0 } else { input.share },
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::mpsc::{RecvTimeoutError, channel},
        thread,
        time::Duration,
    };

    use vde_toolkit::wayland::Knob;

    use super::repeat;

    #[test]
    fn a_knob_that_is_held_goes_on_turning_and_one_that_mutes_does_not() {
        const LONG: Duration = Duration::from_secs(5);
        const A_WHILE: Duration = Duration::from_millis(500);

        let (says, heard) = channel();
        let (turns, turned) = channel();

        thread::spawn(move || repeat(&heard, |knob| turns.send(knob).is_ok()));

        says.send((Knob::Louder, true)).unwrap();

        for _ in 0..3 {
            assert_eq!(turned.recv_timeout(LONG), Ok(Knob::Louder));
        }

        says.send((Knob::Louder, false)).unwrap();
        says.send((Knob::Silent, true)).unwrap();

        while turned.recv_timeout(LONG) != Ok(Knob::Silent) {}

        assert_eq!(turned.recv_timeout(A_WHILE), Err(RecvTimeoutError::Timeout));
    }
}
