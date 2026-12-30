use std::{env, fs, process, time::Duration};

use vde_core::Point;

use super::Desk;

#[test]
fn windows_that_come_back_to_another_compositor_lie_where_they_lay() {
    let path = env::temp_dir().join(format!("vde-windows-{}", process::id()));
    let moved = Point { x: 11, y: 22 };
    let later = |seconds| Duration::from_secs(seconds);

    let mut desk = Desk::new();

    desk.shell.keeps_the_windows_at(path.clone(), later(0));

    let mut program = desk.enter();

    let _first = program.named(&mut desk, "First");
    let second = program.named(&mut desk, "Second");
    let third = program.named(&mut desk, "Third");
    let windows: Vec<_> = desk
        .shell
        .desktop
        .lowest_first()
        .map(|window| window.id)
        .collect();

    desk.shell
        .desktop
        .window_mut(windows[0])
        .unwrap()
        .floating
        .origin = moved;
    desk.shell.bring(windows[0]);
    third.toplevel.set_minimized();
    second.toplevel.set_maximized();
    desk.talk(&mut program);
    program.show(&second, 100, 100);
    desk.talk(&mut program);
    desk.shell.was_stale(Duration::ZERO);
    desk.shell.time_is(later(1));
    drop(desk);

    let mut desk = Desk::new();

    desk.shell.keeps_the_windows_at(path.clone(), later(2));

    let mut program = desk.enter();
    let names = ["Second", "Third", "First"];

    let _panes = names.map(|name| program.named(&mut desk, name));
    let stand: Vec<_> = desk
        .shell
        .desktop
        .latest_first()
        .into_iter()
        .map(|(id, is_minimized)| (desk.shell.toplevels[&id].title.clone(), is_minimized))
        .collect();
    let first = desk.shell.desktop.focused().unwrap();

    assert_eq!(
        stand,
        [
            ("First".to_owned(), false),
            ("Second".to_owned(), false),
            ("Third".to_owned(), true)
        ]
    );
    assert_eq!(first.floating.origin, moved);

    fs::remove_file(path).unwrap();
}
