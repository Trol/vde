use std::rc::Rc;

use vde_load::Process;
use vde_toolkit::{
    Area, Element, Ground, Many, Room, Tone, Typing, Way, Wide,
    widgets::{Icon, Size},
};
use vde_words::{common, sized};

use super::AROUND;
use crate::{
    acting::Deed,
    app::{Message, SEARCH, Sort, Tasks, is_paused, victim_of_a_process},
    naming::{Resource, called, priority_told},
    parts::{View, button, cell, dangerous, drops, entry, fill, fixed, icon, small, text, title},
    tree::{Row, rows_of},
    words,
};

const TALL: f32 = 30.0;
const NUMBER: f32 = 60.0;
const AMOUNT: f32 = 74.0;
const FOLDS: f32 = 18.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Columns {
    Few,
    All,
}

pub fn view(app: &Tasks) -> View {
    let all: Vec<&Process> = app.seen.processes().collect();
    let rows: Rc<[Row]> = rows_of(&all, &app.ranks, &app.folded, &app.sought).into();
    let count = rows.len();

    let head = Element::row(vec![
        fill("title", title(words::all_processes())),
        small(count.to_string(), Tone::Faint),
        fixed(
            "search-room",
            app.grown_by_the_text(230.0),
            Element::Typing(Typing {
                key: SEARCH.to_owned(),
                text: app.sought.clone(),
                unless_typed: words::name_number_or_command().to_owned(),
                icon: Some(Icon::Search),
                takes_the_keys: false,
                is_wide: false,
                selects: None,
                typed: Rc::new(Message::Searches),
                entered: None,
            }),
        ),
    ]);

    let made: Vec<View> = rows
        .iter()
        .filter_map(|row| {
            Some(self::row(
                app,
                app.seen.process(row.who)?,
                row,
                Columns::All,
            ))
        })
        .collect();
    let made: Rc<[View]> = made.into();
    let count = made.len();

    let list = Element::scrolled(
        "processes",
        Element::Many(Many {
            count,
            wide: None,
            tall: TALL,
            is_a_table: true,
            made: Rc::new(move |at| made.get(at).cloned().unwrap_or(Element::Spread)),
            picks: None,
            naming: None,
        }),
    );

    let mut column = vec![
        Element::with_room(
            Room {
                before: AROUND,
                after: AROUND,
                above: AROUND,
                below: 8.0,
            },
            head,
        ),
        heads(app, Columns::All),
        list,
    ];

    column.extend(
        app.laid_open
            .and_then(|who| app.seen.process(who))
            .map(|process| Element::around(AROUND, 8.0, details(app, process, Ground::Card))),
    );
    Element::stacked(column)
}

pub fn heads(app: &Tasks, columns: Columns) -> View {
    let head = |key: &str, name: &str, wide: f32, means: Option<Message>, is_chosen: bool| {
        let tone = if is_chosen { Tone::Accent } else { Tone::Faint };

        fixed_head(key, name, wide, tone, means)
    };
    let by = |resource| app.sort == Sort::By && app.resource == resource;

    let mut row = vec![
        fixed("heads-room", FOLDS, Element::gap(1.0)),
        Area {
            means: Some(Message::SortsByName),
            ..Area::of(
                "head:name",
                text(
                    words::process(),
                    Size::Small,
                    if app.sort == Sort::Named {
                        Tone::Accent
                    } else {
                        Tone::Faint
                    },
                    true,
                ),
            )
        }
        .into(),
        head("number", words::number(), NUMBER, None, false),
    ];

    if columns == Columns::All {
        row.push(head("person", words::person(), NUMBER, None, false));
        row.push(head("priority", words::priority(), AMOUNT, None, false));
    }

    row.extend([
        head("threads", words::threads(), NUMBER, None, false),
        head(
            "processor",
            Resource::Processor.name(),
            AMOUNT,
            Some(Message::SortsBy(Resource::Processor)),
            by(Resource::Processor),
        ),
        head(
            "memory",
            Resource::Memory.name(),
            AMOUNT,
            Some(Message::SortsBy(Resource::Memory)),
            by(Resource::Memory),
        ),
    ]);

    Area {
        around: (AROUND, 0.0),
        least: 28.0,
        ..Area::of("heads", Element::row(row))
    }
    .into()
}

fn fixed_head(key: &str, name: &str, wide: f32, tone: Tone, means: Option<Message>) -> View {
    Area {
        wide: Wide::Fixed(wide),
        means,
        ..Area::of(
            format!("head:{key}"),
            cell(name.to_owned(), wide, tone, true),
        )
    }
    .into()
}

pub fn row(app: &Tasks, process: &Process, row: &Row, columns: Columns) -> View {
    const DEEPER: f32 = 16.0;
    const DEEPEST: usize = 12;

    let is_chosen = app.laid_open == Some(process.who);
    let tone = if is_chosen { Tone::Accent } else { Tone::Plain };
    let quiet = if is_chosen { Tone::Accent } else { Tone::Faint };
    let who = process.who;

    let folds: View = if row.has_children {
        let sign = match (row.is_folded, vde_words::spoken().is_leftward()) {
            (false, _) => Icon::Down,
            (true, false) => Icon::Right,
            (true, true) => Icon::Left,
        };

        Area {
            wide: Wide::Fixed(FOLDS),
            means: Some(Message::Folds(who)),
            ..Area::of(format!("folds:{who:?}"), icon(sign, 14.0, quiet))
        }
        .into()
    } else {
        fixed(format!("no-folds:{who:?}"), FOLDS, Element::gap(14.0))
    };

    let mut told = vec![(who.pid.to_string(), NUMBER)];

    if columns == Columns::All {
        told.push((person_told(app, process), NUMBER));
        told.push((priority_in_a_row(process).to_owned(), AMOUNT));
    }

    let share = Resource::Processor.told_if_any(process.processor);

    told.extend([
        (process.threads.to_string(), NUMBER),
        (share, AMOUNT),
        (sized(process.memory), AMOUNT),
    ]);

    let mut inner = Vec::new();

    if row.depth > 0 {
        inner.push(fixed(
            format!("deeper:{who:?}"),
            DEEPER * row.depth.min(DEEPEST) as f32,
            Element::gap(1.0),
        ));
    }

    inner.push(folds);
    inner.push(fill(
        format!("process-name:{who:?}"),
        text(named(process), Size::Plain, tone, false),
    ));
    inner.extend(
        told.into_iter()
            .map(|(text, wide)| cell(text, wide, quiet, false)),
    );

    Area {
        around: (
            if columns == Columns::All {
                AROUND
            } else {
                12.0
            },
            0.0,
        ),
        least: TALL,
        is_chosen,
        means: Some(Message::LaysOpen(who)),
        ..Area::of(format!("process:{who:?}"), Element::row(inner))
    }
    .into()
}

pub fn details(app: &Tasks, process: &Process, ground: Ground) -> View {
    let who = process.who;
    let command = if process.command.is_empty() {
        process.name.to_string()
    } else {
        process.command.join(" ")
    };
    let can_be_changed = person_told(app, process) == words::you();

    let does = |deed| can_be_changed.then_some(Message::Does(who, deed));
    let is_paused = is_paused(process);

    let priorities = [
        (words::high(), -5),
        (words::normal(), 0),
        (words::low(), 10),
        (words::lowest(), 19),
    ]
    .into_iter()
    .map(|(name, nice)| {
        let sign = if name == priority_told(process) {
            Icon::Check
        } else {
            Icon::Blank
        };

        entry(sign, name, Message::Does(who, Deed::Gives(nice)))
    })
    .collect();
    let priority = if can_be_changed {
        drops(priority_told(process), vec![priorities])
    } else {
        small(priority_told(process), Tone::Plain)
    };

    let first = Element::row(vec![
        fill("command", Element::prose(command.clone(), Tone::Plain)),
        Element::bar_button(Icon::Copy, Some(Message::Copies(command))).told(common::copy()),
    ]);
    let second = Element::row(vec![
        small(words::priority(), Tone::Faint),
        priority,
        small(
            words::threads_count(u64::from(process.threads)),
            Tone::Faint,
        ),
        Element::Spread,
        button(
            Some(if is_paused { Icon::Play } else { Icon::Pause }),
            if is_paused {
                words::go_on()
            } else {
                words::pause()
            },
            does(if is_paused {
                Deed::GoesOn
            } else {
                Deed::Pauses
            }),
        ),
        dangerous(
            "end-process",
            words::end(),
            can_be_changed.then(|| Message::AsksToEnd(victim_of_a_process(process))),
        ),
    ]);

    Area {
        ground,
        around: (14.0, 8.0),
        ..Area::of("details", Element::Several(Way::Close, vec![first, second]))
    }
    .into()
}

fn named(process: &Process) -> String {
    let name = called(process);

    if is_paused(process) {
        format!("{name} \u{b7} {}", words::paused())
    } else {
        name
    }
}

fn person_told(app: &Tasks, process: &Process) -> String {
    if process.person == app.seen.person {
        words::you().to_owned()
    } else {
        app.seen
            .people
            .get(&process.person)
            .cloned()
            .unwrap_or_else(|| process.person.to_string())
    }
}

fn priority_in_a_row(process: &Process) -> &'static str {
    if process.nice == 0 && !process.is_real_time {
        ""
    } else {
        priority_told(process)
    }
}
