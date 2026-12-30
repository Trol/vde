use std::{
    collections::HashMap,
    rc::Rc,
    sync::mpsc::{Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

use vde_core::{Picture, Size};
use vde_programs::Icons;
use vde_toolkit::{
    App, Cell, Desk, Drawn, Element, Place, Ready, Tone,
    config::Switcher as SwitchedBy,
    wayland::{Shows, Switching, ToSwitchTo},
    widgets::{Icon, Ink, Rect, Sketch, mixed},
};

use crate::{error::Result, words};

const SIDE: u32 = 48;
const WIDE: i32 = 112;
const IN_A_ROW: usize = 8;
const AROUND: i32 = 34;
const BETWEEN: i32 = 10;
const NAME: i32 = 36;
const WITHIN: i32 = 10;

#[derive(Default)]
pub struct Pictures {
    known: HashMap<String, Option<Picture>>,
}

struct Switcher {
    windows: Vec<(ToSwitchTo, Option<Picture>)>,
    at: usize,
    steps: Option<Receiver<usize>>,
    looks: Looks,
}

enum Looks {
    Icons,
    Pictures { shows: Shows, grid: Grid },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Grid {
    in_a_row: i32,
    wide: i32,
    tall: i32,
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

impl Grid {
    fn of(count: usize, room: Size) -> Self {
        const WIDTHS: [i32; 6] = [252, 216, 184, 156, 132, 112];
        const OUT_OF_A_HUNDRED: i32 = 92;

        let most = |length: i32| length * OUT_OF_A_HUNDRED / 100 - AROUND + BETWEEN;
        let count = count.max(1) as i32;

        let grid = |wide: i32| Self {
            in_a_row: (most(room.width) / (wide + BETWEEN)).clamp(1, count),
            wide,
            tall: NAME + (wide - 2 * WITHIN) * 10 / 16 + WITHIN,
        };
        let fits = |grid: &Self| {
            let rows = (count + grid.in_a_row - 1) / grid.in_a_row;

            rows * (grid.tall + BETWEEN) <= most(room.height)
        };

        WIDTHS
            .into_iter()
            .map(grid)
            .find(fits)
            .unwrap_or_else(|| grid(WIDTHS[WIDTHS.len() - 1]))
    }

    const fn width(self) -> i32 {
        self.in_a_row * (self.wide + BETWEEN) - BETWEEN + AROUND
    }
}

impl Switcher {
    fn cells(&self) -> (usize, Vec<Element<Message>>) {
        let cell = |(place, (window, picture)): (usize, &(ToSwitchTo, Option<Picture>))| {
            let name = name_of(window).to_owned();
            let is_chosen = place == self.at;

            match &self.looks {
                Looks::Icons => Element::at_most(
                    WIDE as f32,
                    Element::Cell(Cell {
                        name,
                        icon: Icon::Window,
                        picture: picture.clone(),
                        side: SIDE as f32,
                        tone: Tone::Plain,
                        is_chosen,
                        means: None,
                        menu: None,
                    }),
                ),

                Looks::Pictures { shows, grid } => {
                    let (shows, picture) = (shows.clone(), picture.clone());

                    Element::Drawn(Drawn {
                        wide: Some(grid.wide as f32),
                        tall: grid.tall as f32,
                        draw: Rc::new(move |rect, on| {
                            let shown = draw_a_window(rect, on, &name, picture.as_ref(), is_chosen);

                            shows.show(place, shown);
                        }),
                    })
                }
            }
        };
        let in_a_row = match &self.looks {
            Looks::Icons => IN_A_ROW,
            Looks::Pictures { grid, .. } => grid.in_a_row as usize,
        };

        (
            in_a_row,
            self.windows.iter().enumerate().map(cell).collect(),
        )
    }
}

fn draw_a_window(
    rect: Rect,
    on: &mut Sketch<'_>,
    name: &str,
    picture: Option<&Picture>,
    is_chosen: bool,
) -> [i32; 4] {
    const SIGN: f32 = 18.0;
    const BESIDE: f32 = 9.0;
    const RADIUS: f32 = 9.0;

    let wear = *on.wear;
    let ground = mixed(wear.ground, wear.raised, 0.6);

    let behind = if is_chosen {
        mixed(ground, wear.accent, 0.2)
    } else {
        ground
    };
    let (radius, within) = (on.of(RADIUS), on.of(WITHIN as f32));

    if is_chosen {
        let thick = on.of(2.0);

        on.fill(rect, behind, radius);
        on.border(rect, wear.accent, radius, thick);
    }

    let row = Rect {
        x: rect.x + within + on.of(2.0),
        width: rect.width - 2.0 * within,
        height: on.of(NAME as f32),
        ..rect
    };
    let side = on.of(SIGN);

    let sign = Rect { width: side, ..row };

    match picture {
        Some(picture) => on.picture(sign.centered(side, side), picture),
        None => on.icon_within(sign, SIGN, Icon::Window, wear.faint, behind),
    }

    let left = sign.right() + on.of(BESIDE);
    let title = Rect {
        x: left,
        width: row.right() - left,
        ..row
    };
    let shown = Rect::new(
        (rect.x + within).round(),
        row.bottom().round(),
        (rect.width - 2.0 * within).round(),
        (rect.bottom() - within - row.bottom()).round(),
    );
    let thin = on.thin();

    on.left(title, name, Ink::of(wear.text, behind));
    on.fill(shown.inset(-thin), wear.line, on.of(3.0));
    on.fill(shown, wear.floor, on.of(2.0));
    [shown.x, shown.y, shown.width, shown.height].map(|length| length as i32)
}

impl App for Switcher {
    type Message = Message;

    fn title(&self) -> String {
        words::windows().to_owned()
    }

    fn place(&self) -> Place {
        Place::List
    }

    fn size(&self) -> Size {
        const AROUND_ICONS: i32 = 64;

        match &self.looks {
            Looks::Icons => Size {
                width: self.windows.len().clamp(3, IN_A_ROW) as i32 * WIDE + AROUND_ICONS,
                height: WIDE,
            },
            Looks::Pictures { grid, .. } => Size {
                width: grid.width(),
                height: grid.tall,
            },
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
        let (in_a_row, cells) = self.cells();

        let rows = cells.chunks(in_a_row).map(|row| {
            Element::row(
                [Element::Spread]
                    .into_iter()
                    .chain(row.iter().cloned())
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
    Switching {
        windows,
        room,
        shows,
        steps,
    }: Switching,
    by: SwitchedBy,
    pictures: &mut Pictures,
    icons: &mut Icons,
    ready: &Ready,
) -> Result<()> {
    let Some(at) = held_long_enough(&steps) else {
        return Ok(());
    };
    let pictures = pictures.of(&windows, icons);
    let looks = match by {
        SwitchedBy::Icons => Looks::Icons,
        SwitchedBy::Pictures => Looks::Pictures {
            shows,
            grid: Grid::of(windows.len(), room),
        },
    };

    Ok(ready.run(Switcher {
        windows: windows.into_iter().zip(pictures).collect(),
        at,
        steps: Some(steps),
        looks,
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

    use vde_core::Size;

    use super::{Grid, held_long_enough};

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

    #[test]
    fn pictures_get_smaller_before_they_leave_the_screen() {
        let room = Size {
            width: 1280,
            height: 752,
        };
        let height = |count: usize, grid: Grid| {
            count.div_ceil(grid.in_a_row as usize) as i32 * (grid.tall + 10)
        };

        assert_eq!(Grid::of(2, room).in_a_row, 2);

        for count in [1, 4, 9, 20] {
            let grid = Grid::of(count, room);

            assert!(grid.width() <= room.width, "{count}");
            assert!(height(count, grid) <= room.height, "{count}");
        }

        assert!(Grid::of(20, room).wide < Grid::of(2, room).wide);
    }
}
