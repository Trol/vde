use std::{io, thread};

use vde_toolkit::wayland::OpenWindow;
use vde_work::{Asked, Leave};

struct Question {
    program: String,
    asked: Asked,
}

#[derive(Default)]
pub struct Hung {
    questions: Vec<Question>,
}

impl Hung {
    pub fn look_at(&mut self, open: &[OpenWindow], name_of: impl Fn(&OpenWindow) -> String) {
        self.questions.retain(|question| {
            let is_open = open
                .iter()
                .any(|window| window.is_hung && window.app_id == question.program);

            if !is_open {
                question.asked.stop();
            }

            is_open
        });

        for window in open.iter().filter(|window| window.is_hung) {
            let is_asked = self
                .questions
                .iter()
                .any(|question| question.program == window.app_id);

            if !is_asked {
                let asked = Asked::default();

                self.questions.push(Question {
                    program: window.app_id.clone(),
                    asked: asked.clone(),
                });
                ask(window.clone(), &name_of(window), asked);
            }
        }
    }
}

fn ask(window: OpenWindow, name: &str, asked: Asked) {
    let leave = Leave {
        title: format!("{name} does not answer"),
        about: "It may only be busy. What it has not saved is lost if it is ended.".to_owned(),
        grants: "End it".to_owned(),
        denies: "Wait".to_owned(),
        ..Leave::default()
    };

    thread::spawn(move || match leave.put(&asked) {
        Ok(Some(_)) => window.end(),
        Ok(None) => {}
        Err(error) => say(&error),
    });
}

fn say(error: &io::Error) {
    eprintln!("vde-panel: nobody could be asked about what does not answer: {error}");
}
