use std::{collections::BTreeMap, env, fs, process, time::Duration};

use vde_config::{Lies, OwnPlace};
use vde_core::{Rect, Size};
use vde_wm::{Placement, WindowId};
use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;

use super::{Desk, Pane, Program, arranging::arranging, manners::token, screen};
use crate::shell::Guest;

const NOTES: &str = "org.example.Notes";

struct Opened {
    program: Program,
    pane: Pane,
    window: WindowId,
    told: Size,
}

fn choosing(desk: &mut Desk, place: OwnPlace) {
    desk.shell
        .opens_windows_by(&BTreeMap::from([(NOTES.to_owned(), place)]));
}

fn begun(desk: &mut Desk, app_id: &str, asks: impl FnOnce(&Program, &Pane)) -> (Program, Pane) {
    let mut program = desk.enter();
    let pane = program.uncommitted();

    pane.toplevel.set_app_id(app_id.to_owned());
    asks(&program, &pane);
    pane.surface.commit();
    desk.talk(&mut program);
    (program, pane)
}

fn drawn(desk: &mut Desk, (mut program, pane): (Program, Pane)) -> Opened {
    let (width, height, _) = program.heard.configured.last().unwrap().clone();
    let told = Size { width, height };

    program.show(
        &pane,
        if width == 0 { 300 } else { width },
        if height == 0 { 200 } else { height },
    );
    desk.talk(&mut program);

    Opened {
        program,
        pane,
        window: desk.shell.desktop.latest_first()[0].0,
        told,
    }
}

fn opened(desk: &mut Desk, app_id: &str) -> Opened {
    let begun = begun(desk, app_id, |_, _| {});

    drawn(desk, begun)
}

fn placement(desk: &Desk, window: WindowId) -> Placement {
    desk.shell.desktop.window(window).unwrap().placement
}

fn area(desk: &Desk, window: WindowId) -> Rect {
    desk.shell
        .area_of_window(desk.shell.desktop.window(window).unwrap())
}

#[test]
fn a_program_that_is_to_float_does_so_at_its_size_until_it_is_arranged_by_hand() {
    let mut desk = arranging();

    choosing(
        &mut desk,
        OwnPlace {
            lies: Some(Lies::Floating),
            width: Some(640),
            height: Some(480),
            ..OwnPlace::default()
        },
    );

    let other = opened(&mut desk, "org.example.Other");
    let notes = opened(&mut desk, NOTES);

    assert_eq!(
        notes.told,
        Size {
            width: 640,
            height: 480
        }
    );
    assert_eq!(area(&desk, notes.window), Rect::new(180, 160, 640, 480));
    assert_eq!(area(&desk, other.window), Rect::new(0, 0, 1000, 800));

    desk.shell.arranges_windows(false);
    desk.shell.arranges_windows(true);

    assert_eq!(placement(&desk, other.window), Placement::Arranged);
    assert_eq!(placement(&desk, notes.window), Placement::Floating);

    desk.shell.float_the_focused_or_not();

    assert_eq!(placement(&desk, notes.window), Placement::Arranged);

    desk.shell.arranges_windows(false);
    desk.shell.arranges_windows(true);

    assert_eq!(placement(&desk, notes.window), Placement::Arranged);
}

#[test]
fn a_program_opens_maximized_or_over_the_whole_screen_and_goes_back_to_its_size() {
    for (lies, placement_then) in [
        (Lies::Maximized, Placement::Maximized),
        (Lies::FullScreen, Placement::Fullscreen),
    ] {
        let mut desk = Desk::new();

        choosing(
            &mut desk,
            OwnPlace {
                lies: Some(lies),
                width: Some(640),
                height: Some(480),
                ..OwnPlace::default()
            },
        );

        let mut notes = opened(&mut desk, NOTES);

        assert_eq!(
            notes.told,
            Size {
                width: 1000,
                height: 800
            }
        );
        assert_eq!(placement(&desk, notes.window), placement_then);

        match lies {
            Lies::FullScreen => notes.pane.toplevel.unset_fullscreen(),
            _ => notes.pane.toplevel.unset_maximized(),
        }

        desk.talk(&mut notes.program);

        assert_eq!(placement(&desk, notes.window), Placement::Floating);
        assert_eq!(area(&desk, notes.window), Rect::new(180, 160, 640, 480));
    }
}

#[test]
fn a_program_opens_on_its_desktop_and_only_one_that_was_called_takes_the_person_there() {
    for is_called in [false, true] {
        let mut desk = Desk::new();
        let mut panel = desk.let_in(Guest::Part);

        desk.shell.has_desks(3, false);
        choosing(
            &mut desk,
            OwnPlace {
                desktop: Some(2),
                ..OwnPlace::default()
            },
        );

        let token = is_called.then(|| token(&mut desk, &mut panel));
        let begun = begun(&mut desk, NOTES, |program, pane| {
            if let Some(token) = token {
                program
                    .global::<XdgActivationV1>()
                    .activate(token, &pane.surface);
            }
        });
        let notes = drawn(&mut desk, begun);

        assert_eq!(desk.shell.desktop.desk_of(notes.window), Some(1));
        assert_eq!(desk.shell.desktop.is_here(notes.window), is_called);
        assert_eq!(
            desk.shell.toplevels[&notes.window].asks_to_be_seen,
            !is_called
        );
    }
}

#[test]
fn a_program_takes_its_place_among_the_others_on_its_desktop() {
    let mut desk = arranging();

    choosing(
        &mut desk,
        OwnPlace {
            desktop: Some(2),
            ..OwnPlace::default()
        },
    );

    let _here = opened(&mut desk, "org.example.Other");
    let first = opened(&mut desk, NOTES);

    assert_eq!(first.told.width, 1000);

    let second = opened(&mut desk, NOTES);

    assert_eq!(second.told.width, 500);
    assert_eq!(placement(&desk, second.window), Placement::Arranged);
}

#[test]
fn a_program_opens_on_its_screen_while_that_is_there() {
    let place = OwnPlace {
        screen: Some("DP-2".to_owned()),
        ..OwnPlace::default()
    };
    let mut desk = Desk::new();

    choosing(&mut desk, place);

    let notes = opened(&mut desk, NOTES);

    assert_eq!(area(&desk, notes.window).origin.x, 350);

    desk.shell
        .show_on(vec![screen("DP-1", 1.0), screen("DP-2", 1.0)]);

    let notes = opened(&mut desk, NOTES);

    assert_eq!(area(&desk, notes.window).origin.x, 1350);
}

#[test]
fn a_desktop_that_is_not_there_counts_for_nothing() {
    let mut desk = Desk::new();

    choosing(
        &mut desk,
        OwnPlace {
            desktop: Some(9),
            ..OwnPlace::default()
        },
    );

    let notes = opened(&mut desk, NOTES);

    assert!(desk.shell.desktop.is_here(notes.window));
}

#[test]
fn dialogs_and_windows_of_one_size_and_other_programs_are_left_as_they_are() {
    let mut desk = Desk::new();

    choosing(
        &mut desk,
        OwnPlace {
            lies: Some(Lies::Maximized),
            width: Some(640),
            height: Some(480),
            ..OwnPlace::default()
        },
    );

    let other = opened(&mut desk, "org.example.Other");
    let begun = begun(&mut desk, NOTES, |_, pane| {
        pane.toplevel.set_min_size(320, 240);
        pane.toplevel.set_max_size(320, 240);
    });
    let fixed = drawn(&mut desk, begun);

    for window in [other.window, fixed.window] {
        assert_eq!(placement(&desk, window), Placement::Floating);
        assert_eq!(area(&desk, window).size.width, 300);
    }

    let mut notes = opened(&mut desk, &NOTES.to_lowercase());

    assert_eq!(placement(&desk, notes.window), Placement::Maximized);

    let dialog = notes.program.uncommitted();

    dialog.toplevel.set_app_id(NOTES.to_owned());
    dialog.toplevel.set_parent(Some(&notes.pane.toplevel));
    dialog.surface.commit();
    desk.talk(&mut notes.program);
    notes.program.show(&dialog, 200, 100);
    desk.talk(&mut notes.program);

    let window = desk.shell.desktop.focused().unwrap().id;

    assert_ne!(window, notes.window);
    assert_eq!(placement(&desk, window), Placement::Floating);
}

#[test]
fn a_window_that_comes_back_after_a_compositor_failed_lies_where_it_was() {
    let path = env::temp_dir().join(format!("vde-chosen-{}", process::id()));
    let place = OwnPlace {
        lies: Some(Lies::Maximized),
        desktop: Some(2),
        ..OwnPlace::default()
    };
    let mut desk = Desk::new();

    desk.shell.has_desks(3, false);
    desk.shell
        .keeps_the_windows_at(path.clone(), Duration::ZERO);

    let _notes = opened(&mut desk, NOTES);

    desk.shell.was_stale(Duration::ZERO);
    desk.shell.time_is(Duration::from_secs(1));
    drop(desk);

    let mut desk = Desk::new();

    desk.shell.has_desks(3, false);
    choosing(&mut desk, place);
    desk.shell
        .keeps_the_windows_at(path.clone(), Duration::from_secs(2));

    let notes = opened(&mut desk, NOTES);

    assert_eq!(placement(&desk, notes.window), Placement::Floating);
    assert_eq!(desk.shell.desktop.desk_of(notes.window), Some(0));

    fs::remove_file(path).unwrap();
}
