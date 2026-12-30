use std::{
    collections::HashMap,
    sync::mpsc::{Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

use vde_core::{Picture, Size};
use vde_programs::Icons;
use vde_toolkit::{
    App, Cell, Desk, Element, Place, Ready, Tone,
    wayland::{Switching, ToSwitchTo},
    widgets::Icon,
};

use crate::error::Result;

const SIDE: u32 = 48;
const WIDE: i32 = 112;
const IN_A_ROW: usize = 8;

#[derive(Default)]
pub struct Pictures {
    known: HashMap<String, Option<Picture>>,
}

struct Switcher {
    windows: Vec<(ToSwitchTo, Option<Picture>)>,
    at: usize,
    steps: Option<Receiver<usize>>,
}

#[derive(Clone, Copy, Debug)]
enum Message {
    Chosen(usize),
    Over,
}

impl Pictures {
    pub fn forget(&mut self) {
        self.known.clear();
    }

    fn of(&mut self, windows: &[ToSwitchTo], icons: &mut Icons) -> Vec<Option<Picture>> {
        let is_known = |app_id: &str| self.known.contains_key(app_id);

        if windows.iter().any(|window| !is_known(&window.app_id)) {
            let programs = vde_programs::all();

            for window in windows {
                self.known.entry(window.app_id.clone()).or_insert_with(|| {
                    let program = vde_programs::of_a_window(&programs, &window.app_id)?;

                    icons.drawn(program.icon.as_deref()?, SIDE)
                });
            }
        }

        windows
            .iter()
            .map(|window| self.known.get(&window.app_id).cloned().flatten())
            .collect()
    }
}

impl App for Switcher {
    type Message = Message;

    fn title(&self) -> String {
        "Windows".to_owned()
    }

    fn place(&self) -> Place {
        Place::List
    }

    fn size(&self) -> Size {
        const AROUND: i32 = 64;

        let columns = self.windows.len().clamp(3, IN_A_ROW) as i32;

        Size {
            width: columns * WIDE + AROUND,
            height: WIDE,
        }
    }

    fn begin(&mut self, desk: &mut Desk<Message>) {
        let post = desk.post();

        if let Some(steps) = self.steps.take() {
            thread::spawn(move || {
                for at in steps {
                    if !post.send(Message::Chosen(at)) {
                        return;
                    }
                }

                post.send(Message::Over);
            });
        }
    }

    fn view(&self) -> Element<Message> {
        let tile = |(place, (window, picture)): (usize, &(ToSwitchTo, Option<Picture>))| {
            Element::Cell(Cell {
                name: name_of(window).to_owned(),
                icon: Icon::Window,
                picture: picture.clone(),
                side: SIDE as f32,
                tone: Tone::Plain,
                is_chosen: place == self.at,
                means: None,
                menu: None,
            })
        };
        let tiles: Vec<_> = self.windows.iter().enumerate().map(tile).collect();
        let rows = tiles.chunks(IN_A_ROW).map(|row| {
            let row = row
                .iter()
                .map(|tile| Element::at_most(WIDE as f32, tile.clone()));

            Element::row(
                [Element::Spread]
                    .into_iter()
                    .chain(row)
                    .chain([Element::Spread])
                    .collect(),
            )
        });

        Element::card(Element::column(rows.collect()))
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Chosen(at) => self.at = at,
            Message::Over => desk.close(),
        }
    }
}

fn name_of(window: &ToSwitchTo) -> &str {
    if window.title.trim().is_empty() {
        &window.app_id
    } else {
        &window.title
    }
}

pub fn show(
    Switching { windows, steps }: Switching,
    pictures: &mut Pictures,
    icons: &mut Icons,
    ready: &Ready,
) -> Result<()> {
    let Some(at) = held_long_enough(&steps) else {
        return Ok(());
    };
    let pictures = pictures.of(&windows, icons);

    Ok(ready.run(Switcher {
        windows: windows.into_iter().zip(pictures).collect(),
        at,
        steps: Some(steps),
    })?)
}

fn held_long_enough(steps: &Receiver<usize>) -> Option<usize> {
    const A_MOMENT: Duration = Duration::from_millis(90);

    let until = Instant::now() + A_MOMENT;
    let mut at = 0;

    loop {
        match steps.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(step) => at = step,
            Err(RecvTimeoutError::Timeout) => return Some(at),
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc::channel, thread, time::Duration};

    use super::held_long_enough;

    #[test]
    fn a_quick_switch_shows_no_list_and_a_longer_one_begins_where_it_stands() {
        let (says, steps) = channel();

        says.send(1).unwrap();
        drop(says);
        assert_eq!(held_long_enough(&steps), None);

        let (says, steps) = channel();
        let holds = thread::spawn(move || {
            says.send(1).unwrap();
            says.send(2).unwrap();
            thread::sleep(Duration::from_millis(400));
        });

        assert_eq!(held_long_enough(&steps), Some(2));
        holds.join().unwrap();
    }
}
