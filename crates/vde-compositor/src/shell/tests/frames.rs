use std::os::fd::AsFd;

use vde_core::{Point, Rect, Size};
use vde_protocol::client::{
    vde_icons_v1::{self, VdeIconsV1},
    vde_shell_v1::VdeShellV1,
};
use vde_widgets::{Measure, Part, Thickness};
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    protocol::{wl_compositor::WlCompositor, wl_region::WlRegion},
};
use wayland_protocols::xdg::{
    decoration::zv1::client::{
        zxdg_decoration_manager_v1::ZxdgDecorationManagerV1,
        zxdg_toplevel_decoration_v1::{Mode, ZxdgToplevelDecorationV1},
    },
    shell::client::xdg_toplevel::State,
};

use super::{Desk, Heard, LEFT, Look, MENU, Pane, Program};
use crate::shell::{Bars, Guest, Piece, Placed, Shape};

const HIGH: i32 = 40;

impl Dispatch<VdeIconsV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &VdeIconsV1,
        event: vde_icons_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let vde_icons_v1::Event::Wanted { app_id, side } = event {
            heard.icons_wanted.push((app_id, side));
        }
    }
}

struct Titled {
    desk: Desk,
    program: Program,
    pane: Pane,
    decoration: ZxdgToplevelDecorationV1,
    bar: i32,
}

fn with_bars() -> (Desk, i32) {
    let mut desk = Desk::new();

    desk.shell.has_bars(Bars {
        measure: Measure::like(1.0, 8.0, 17.0),
        thickness: Thickness::Usual,
        shows_icons: true,
    });

    let bar = desk.shell.height_of_a_bar();

    assert!((HIGH - 8..HIGH + 8).contains(&bar), "{bar}");
    (desk, bar)
}

fn titled(width: i32, height: i32) -> Titled {
    let (mut desk, bar) = with_bars();
    let mut program = desk.enter();

    let _pointer = program.seat();
    let pane = program.pane();
    let decoration = program
        .global::<ZxdgDecorationManagerV1>()
        .get_toplevel_decoration(&pane.toplevel, &program.handle, ());

    pane.toplevel.set_title("Notes".to_owned());
    desk.talk(&mut program);
    program.show(&pane, width, height);
    desk.talk(&mut program);

    Titled {
        desk,
        program,
        pane,
        decoration,
        bar,
    }
}

impl Titled {
    fn pieces(&self) -> Vec<(Piece, Rect)> {
        self.desk
            .shell
            .placed()
            .iter()
            .map(|Placed { piece, area, .. }| (*piece, *area))
            .collect()
    }

    fn frame(&self) -> Rect {
        self.desk.shell.placed()[0].round.unwrap().area
    }

    fn told(&self) -> (i32, i32) {
        let (width, height, _) = self.program.heard.configured.last().unwrap();

        (*width, *height)
    }
}

#[test]
fn a_program_that_leaves_its_frame_to_us_gets_a_bar_above_what_it_draws() {
    let mut titled = titled(300, 200);

    let bar = titled.bar;
    let frame = titled.frame();

    assert_eq!(titled.program.heard.decorated, [Mode::ServerSide]);
    assert_eq!((frame.size.width, frame.size.height), (300, 200 + bar));

    let Rect { origin, .. } = frame;
    let below = Rect::new(origin.x, origin.y + bar, 300, 200);

    assert_eq!(
        titled.pieces()[1..],
        [
            (Piece::Picture, below),
            (Piece::Bar, Rect::new(origin.x, origin.y, 300, bar)),
            (Piece::Line, frame),
        ]
    );

    titled.pane.toplevel.set_maximized();
    titled.desk.talk(&mut titled.program);

    assert_eq!(titled.told(), (1000, 800 - bar));

    titled.program.show(&titled.pane, 1000, 800 - bar);
    titled.desk.talk(&mut titled.program);

    assert_eq!(
        titled.pieces(),
        [
            (Piece::Picture, Rect::new(0, bar, 1000, 800 - bar)),
            (Piece::Bar, Rect::new(0, 0, 1000, bar)),
        ]
    );

    titled.pane.toplevel.set_fullscreen(None);
    titled.desk.talk(&mut titled.program);

    assert_eq!(titled.told(), (1000, 800));

    titled.program.show(&titled.pane, 1000, 800);
    titled.desk.talk(&mut titled.program);

    assert_eq!(
        titled.pieces(),
        [(Piece::Picture, Rect::new(0, 0, 1000, 800))]
    );
}

#[test]
fn a_program_that_draws_its_own_frame_is_left_alone() {
    let mut titled = titled(300, 200);

    titled.decoration.set_mode(Mode::ClientSide);
    titled.desk.talk(&mut titled.program);
    titled.program.show(&titled.pane, 300, 240);
    titled.desk.talk(&mut titled.program);

    assert_eq!(
        titled.program.heard.decorated,
        [Mode::ServerSide, Mode::ClientSide]
    );
    assert!(
        titled
            .pieces()
            .iter()
            .all(|(piece, _)| *piece == Piece::Picture)
    );
}

#[test]
fn a_window_is_led_closed_and_enlarged_by_its_bar() {
    let mut titled = titled(300, 200);

    let frame = titled.frame();
    let (x, y) = (frame.origin.x, frame.origin.y);
    let middle = y + titled.bar / 2;

    titled.desk.point_at(x + 100, middle);
    titled.desk.press(LEFT);
    titled.desk.point_at(x + 130, middle + 20);
    titled.desk.release(LEFT);

    assert_eq!(
        titled.frame().origin,
        Point {
            x: x + 30,
            y: y + 20
        }
    );
    assert_eq!(titled.program.heard.pointed, []);

    let right = x + 30 + 300;

    titled.desk.point_at(right - 20, middle + 20);
    titled.desk.press(LEFT);
    titled.desk.point_at(right - 150, middle + 20);
    titled.desk.release(LEFT);
    titled.desk.talk(&mut titled.program);

    assert_eq!(titled.program.heard.closed, 0);

    titled.desk.point_at(right - 20, middle + 20);
    titled.desk.press(LEFT);
    titled.desk.release(LEFT);
    titled.desk.talk(&mut titled.program);

    assert_eq!(titled.program.heard.closed, 1);

    titled.desk.point_at(x + 130, middle + 20);

    for _ in 0..2 {
        titled.desk.press(LEFT);
        titled.desk.release(LEFT);
    }

    titled.desk.talk(&mut titled.program);

    let (.., states) = titled.program.heard.configured.last().unwrap();

    assert!(states.contains(&State::Maximized));
}

#[test]
fn a_window_is_resized_from_around_it_unless_it_is_of_one_size() {
    let mut titled = titled(300, 200);

    let frame = titled.frame();
    let (right, bottom) = (frame.right(), frame.bottom());

    titled.desk.point_at(right + 3, bottom + 3);

    assert_eq!(
        titled.desk.shell.pointer().unwrap().look,
        Look::Shape(Shape::SeResize)
    );

    titled.desk.press(LEFT);
    titled.desk.point_at(right + 53, bottom + 33);
    titled.desk.talk(&mut titled.program);

    assert_eq!(titled.told(), (350, 230));

    titled.desk.release(LEFT);

    titled.program.show(&titled.pane, 350, 230);
    titled.pane.toplevel.set_min_size(350, 230);
    titled.pane.toplevel.set_max_size(350, 230);
    titled.pane.surface.commit();
    titled.desk.talk(&mut titled.program);
    titled.desk.point_at(right + 53, bottom + 33);

    assert_eq!(
        titled.desk.shell.pointer().unwrap().look,
        Look::Shape(Shape::Default)
    );
}

#[test]
fn a_window_without_corners_of_its_own_is_cut_round_and_one_with_margins_is_not() {
    let (mut desk, _) = with_bars();
    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 300, 200);
    let rounds = |desk: &Desk| {
        desk.shell
            .placed()
            .iter()
            .filter(|placed| placed.round.is_some_and(|round| round.corner > 0.0))
            .count()
    };

    assert_eq!(rounds(&desk), 0);

    let whole: WlRegion = program
        .global::<WlCompositor>()
        .create_region(&program.handle, ());

    whole.add(0, 0, 300, 200);
    pane.surface.set_opaque_region(Some(&whole));
    pane.surface.commit();
    desk.talk(&mut program);

    assert_eq!(rounds(&desk), 3);

    pane.shell.set_window_geometry(10, 10, 280, 180);
    pane.surface.commit();
    desk.talk(&mut program);

    assert_eq!(rounds(&desk), 0);
}

#[test]
fn a_menu_opens_below_what_it_belongs_to_and_not_below_the_bar() {
    let mut titled = titled(300, 200);

    let Point { x, y } = titled.frame().origin;

    titled
        .program
        .opened_menu(&mut titled.desk, &titled.pane.shell, false);

    let (_, menu) = *titled.pieces().last().unwrap();

    assert_eq!(menu.size, MENU);
    assert_eq!(
        menu.origin,
        Point {
            x: x + 10,
            y: y + titled.bar + 20
        }
    );
}

#[test]
fn a_bar_shows_the_name_and_what_is_pointed_at() {
    let mut titled = titled(300, 200);

    let frame = titled.desk.shell.placed()[0].surface;
    let area = titled.frame();

    titled
        .desk
        .point_at(area.right() - 20, area.origin.y + titled.bar / 2);

    let told = titled.desk.shell.frame_of(frame).unwrap();

    assert_eq!(told.title, "Notes");
    assert_eq!(told.pointed, Some(Part::Close));
    assert!(told.look.is_active && told.look.can_maximize);

    titled.pane.toplevel.destroy();
    titled.pane.shell.destroy();
    titled.desk.talk(&mut titled.program);

    assert_eq!(titled.desk.shell.frame_of(frame), None);
    assert!(titled.desk.shell.forgotten().contains(&frame));
}

#[test]
fn the_icon_of_a_program_is_asked_for_once_and_shown_once_it_is_found() {
    const SIDE: u32 = 18;

    let mut titled = titled(300, 200);

    let mut finder = titled.desk.let_in(Guest::Part);

    let icons = finder.global::<VdeShellV1>().get_icons(&finder.handle, ());

    titled.pane.toplevel.set_app_id("notes".to_owned());
    titled.desk.talk(&mut titled.program);
    titled.desk.talk(&mut finder);

    assert_eq!(finder.heard.icons_wanted, [("notes".to_owned(), SIDE)]);

    let frame = titled.desk.shell.placed()[0].surface;
    let has_a_place = |desk: &Desk| desk.shell.frame_of(frame).unwrap().look.has_an_icon;

    assert!(has_a_place(&titled.desk));
    assert_eq!(titled.desk.shell.icon_of("notes", SIDE), None);

    let pixels = Program::memory(SIDE as usize * 4);

    icons.show("notes".to_owned(), SIDE, SIDE as i32, 1, pixels.as_fd());
    titled.desk.talk(&mut finder);

    let found = titled.desk.shell.icon_of("notes", SIDE).unwrap();

    assert_eq!(
        found.size,
        Size {
            width: SIDE as i32,
            height: 1
        }
    );

    icons.forget();
    titled.desk.talk(&mut finder);

    assert_eq!(finder.heard.icons_wanted.len(), 2);

    icons.show_none("notes".to_owned(), SIDE);
    titled.desk.talk(&mut finder);

    assert!(!has_a_place(&titled.desk));
}
