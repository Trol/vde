use vde_toolkit::{
    Area, Element, Ground, Tone, Way, Wide,
    widgets::{Icon, Size},
};

use super::SIDEBAR;
use crate::{
    app::{Message, Page, Sort, Tasks},
    naming::Resource,
    parts::{View, drops, entry, fill, icon, line, picture_of, small, text},
    roster::Task,
    words,
};

pub fn view(app: &Tasks) -> View {
    let mut list = vec![this_computer(app), heading_of_the_programs(app)];

    list.extend(app.in_front().map(|task| program(app, task)));

    let mut behind = app.in_the_background().peekable();

    if behind.peek().is_some() {
        list.push(heading(
            "in-the-background",
            vec![Element::label(words::in_the_background())],
        ));
        list.extend(behind.map(|task| program(app, task)));
    }

    let stopped = app.stopped();
    let services = place(
        app,
        ("services", Icon::Settings, words::services()),
        Page::Services,
        (stopped > 0).then(|| small(words::stopped_count(stopped as u64), Tone::Warning)),
    );
    let processes = place(
        app,
        ("all-processes", Icon::List, words::all_processes()),
        Page::Processes,
        (!app.seen.tasks.is_empty())
            .then(|| small(app.seen.processes().count().to_string(), Tone::Faint)),
    );

    Area {
        ground: Ground::Bar,
        wide: Wide::Fixed(app.grown_by_the_text(SIDEBAR)),
        around: (8.0, 8.0),
        ..Area::of(
            "sidebar-ground",
            Element::stacked(vec![
                Element::scrolled("sidebar", Element::Several(Way::Flush, list)),
                Element::gap(6.0),
                line(),
                Element::gap(6.0),
                services,
                processes,
            ]),
        )
    }
    .into()
}

fn this_computer(app: &Tasks) -> View {
    let is_chosen = app.page == Page::Machine;
    let (tone, quiet) = tones(is_chosen);
    let numbers = app.seen.numbers();
    let told: Vec<String> = [Resource::Processor, Resource::Memory, Resource::Disk]
        .into_iter()
        .map(|resource| resource.told(resource.of(&numbers)))
        .collect();
    let mut lines = vec![text(words::this_computer(), Size::Plain, tone, true)];

    if app.seen.is_measured {
        lines.push(small(told.join(" \u{b7} "), quiet));
    }

    Area {
        around: (12.0, 4.0),
        least: 46.0,
        is_chosen,
        means: Some(Message::Goes(Page::Machine)),
        ..Area::of(
            "this-computer",
            Element::row(vec![
                icon(Icon::Screen, 18.0, tone),
                fill("this-computer-told", Element::Several(Way::Flush, lines)),
            ]),
        )
    }
    .into()
}

fn heading_of_the_programs(app: &Tasks) -> View {
    let by = match app.sort {
        Sort::By => app.resource.name(),
        Sort::Named => vde_words::common::name(),
    };
    let ticked = |is_chosen| if is_chosen { Icon::Check } else { Icon::Blank };
    let mut resources: Vec<_> = [
        Resource::Processor,
        Resource::Memory,
        Resource::Graphics,
        Resource::Disk,
    ]
    .into_iter()
    .map(|resource| {
        let is_chosen = app.sort == Sort::By && app.resource == resource;

        entry(
            ticked(is_chosen),
            resource.name(),
            Message::SortsBy(resource),
        )
    })
    .collect();

    resources.push(entry(
        ticked(app.sort == Sort::Named),
        vde_words::common::name(),
        Message::SortsByName,
    ));

    heading(
        "programs",
        vec![
            fill("programs-name", Element::label(words::programs())),
            drops(by, vec![resources]).told(words::sorted_by()),
        ],
    )
}

fn heading(key: &str, all: Vec<View>) -> View {
    Area {
        around: (12.0, 0.0),
        least: 30.0,
        ..Area::of(format!("heading:{key}"), Element::row(all))
    }
    .into()
}

fn program(app: &Tasks, task: &Task) -> View {
    let is_chosen = app.page == Page::Task(task.key.clone());
    let (tone, quiet) = tones(is_chosen);
    let is_hung = task.is_hung();
    let number = app.resource.told_if_any(app.resource.of(&task.numbers));

    let mut lines = vec![text(&task.name, Size::Plain, tone, false)];

    if is_hung {
        lines.push(small(words::does_not_answer(), Tone::Warning));
    }

    let mut row = vec![
        picture_of(task, 20.0),
        fill(
            format!("name:{:?}", task.key),
            Element::Several(Way::Flush, lines),
        ),
    ];

    if is_hung {
        row.push(icon(Icon::Warning, 16.0, Tone::Warning));
    } else if app.seen.is_measured && !number.is_empty() {
        row.push(small(number, quiet));
    }

    Area {
        around: (12.0, 2.0),
        least: if is_hung { 46.0 } else { 34.0 },
        is_chosen,
        means: Some(Message::Goes(Page::Task(task.key.clone()))),
        ..Area::of(format!("task:{:?}", task.key), Element::row(row))
    }
    .into()
}

fn place(
    app: &Tasks,
    (key, sign, name): (&str, Icon, &str),
    page: Page,
    end: Option<View>,
) -> View {
    let is_chosen = app.page == page;
    let (tone, _) = tones(is_chosen);

    let mut row = vec![
        icon(sign, 18.0, if is_chosen { tone } else { Tone::Faint }),
        fill(format!("{key}:name"), text(name, Size::Plain, tone, false)),
    ];

    row.extend(end);

    Area {
        around: (12.0, 2.0),
        least: 34.0,
        is_chosen,
        means: Some(Message::Goes(page)),
        ..Area::of(key, Element::row(row))
    }
    .into()
}

const fn tones(is_chosen: bool) -> (Tone, Tone) {
    if is_chosen {
        (Tone::Accent, Tone::Accent)
    } else {
        (Tone::Plain, Tone::Faint)
    }
}
