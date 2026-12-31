use std::{
    os::{fd::AsFd, unix::net::UnixStream},
    time::Duration,
};

use vde_core::{Point, Rect, Scale, Size};
use vde_input::Input;
use vde_protocol::x11::client::{
    vde_x11_v1::{self, VdeX11V1},
    vde_x11_window_v1::{self, Manner, State, VdeX11WindowV1},
};
use vde_widgets::{Measure, Thickness};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, delegate_noop,
    protocol::{
        wl_compositor::WlCompositor, wl_output::WlOutput, wl_seat::WlSeat, wl_surface::WlSurface,
    },
};
use wayland_protocols::{
    xdg::xdg_output::zv1::client::zxdg_output_manager_v1::ZxdgOutputManagerV1,
    xwayland::{
        keyboard_grab::zv1::client::{
            zwp_xwayland_keyboard_grab_manager_v1::ZwpXwaylandKeyboardGrabManagerV1,
            zwp_xwayland_keyboard_grab_v1::ZwpXwaylandKeyboardGrabV1,
        },
        shell::v1::client::{
            xwayland_shell_v1::XwaylandShellV1, xwayland_surface_v1::XwaylandSurfaceV1,
        },
    },
};

use super::{
    Desk, Guest, Heard, LEFT, LETTER, Pointed, Program, answering::are_hung, screen,
    watcher::watching,
};
use crate::shell::{density::Density, frames::Bars, surface::SurfaceId};

const SERIAL: u32 = 7;

#[derive(Debug, Default)]
pub struct Notes {
    pub screens_at: Vec<(i32, i32)>,
    pub screen_scales: Vec<i32>,
    densities: Vec<u32>,
    bar: u32,
    free: Vec<Rect>,
    lies: Vec<Rect>,
    states: Vec<State>,
    closes: usize,
    pings: Vec<u32>,
    ends: usize,
}

struct Old {
    desk: Desk,
    part: Program,
    server: Program,
    manager: VdeX11V1,
}

impl Dispatch<VdeX11V1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &VdeX11V1,
        event: vde_x11_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            vde_x11_v1::Event::Density { parts } => heard.of_x11.densities.push(parts),
            vde_x11_v1::Event::Bar { height } => heard.of_x11.bar = height,

            vde_x11_v1::Event::Free {
                x,
                y,
                width,
                height,
            } => heard.of_x11.free.push(Rect::new(x, y, width, height)),

            _ => {}
        }
    }
}

impl Dispatch<VdeX11WindowV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &VdeX11WindowV1,
        event: vde_x11_window_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            vde_x11_window_v1::Event::Configure {
                x,
                y,
                width,
                height,
            } => heard.of_x11.lies.push(Rect::new(x, y, width, height)),

            vde_x11_window_v1::Event::States { states } => {
                heard.of_x11.states.push(states.into_result().unwrap());
            }

            vde_x11_window_v1::Event::Close => heard.of_x11.closes += 1,
            vde_x11_window_v1::Event::Ping { serial } => heard.of_x11.pings.push(serial),
            vde_x11_window_v1::Event::End => heard.of_x11.ends += 1,
            _ => {}
        }
    }
}

delegate_noop!(Heard: XwaylandShellV1);
delegate_noop!(Heard: XwaylandSurfaceV1);
delegate_noop!(Heard: ZwpXwaylandKeyboardGrabManagerV1);
delegate_noop!(Heard: ZwpXwaylandKeyboardGrabV1);

impl Old {
    fn grabs(&self, surface: &WlSurface) -> ZwpXwaylandKeyboardGrabV1 {
        let manager: ZwpXwaylandKeyboardGrabManagerV1 = self.server.global();
        let seat: WlSeat = self.server.global();

        manager.grab_keyboard(surface, &seat, &self.server.handle, ())
    }

    fn new() -> Self {
        Self::on(Desk::new())
    }

    fn with_bars() -> Self {
        let mut desk = Desk::new();

        desk.shell.has_bars(Bars {
            measure: Measure::like(1.0, 8.0, 17.0),
            thickness: Thickness::Usual,
            shows_icons: true,
            are_buttons_first: false,
        });
        Self::on(desk)
    }

    fn on(mut desk: Desk) -> Self {
        let mut part = desk.let_in(Guest::Part);

        let manager: VdeX11V1 = part.global();
        let (ours, theirs) = UnixStream::pair().unwrap();

        manager.let_in(ours.as_fd());
        desk.talk(&mut part);

        let server = desk.met_over(theirs);

        Self {
            desk,
            part,
            server,
            manager,
        }
    }

    fn on_a_screen_scaled(factor: f64) -> Self {
        let mut desk = Desk::new();

        desk.shell.show_on(vec![screen("DP-1", factor)]);
        Self::on(desk)
    }

    fn surface_of_the_picture(&self) -> SurfaceId {
        self.desk.shell.placed().last().unwrap().surface
    }

    fn told_of(&self, serial: u32, lies: Rect, manners: Manner) -> VdeX11WindowV1 {
        let window = self.manager.get_window(&self.part.handle, ());

        describe(&window, serial, lies, manners);
        window
    }

    fn drawn(&self, serial: u32) -> WlSurface {
        let surface = self.server.surface();
        let shell: XwaylandShellV1 = self.server.global();

        let raw = shell.get_xwayland_surface(&surface, &self.server.handle, ());

        raw.set_serial(serial, 0);
        surface
    }

    fn shows(&self, surface: &WlSurface, width: i32, height: i32) {
        surface.attach(Some(&self.server.buffer(width, height)), 0, 0);
        surface.commit();
    }

    fn talk(&mut self) {
        self.desk.talk(&mut self.part);
        self.desk.talk(&mut self.server);
        self.desk.talk(&mut self.part);
    }

    fn opened(&mut self, lies: Rect, manners: Manner) -> (VdeX11WindowV1, WlSurface) {
        let window = self.told_of(SERIAL, lies, manners);
        let surface = self.drawn(SERIAL);

        self.shows(&surface, lies.size.width, lies.size.height);
        self.talk();
        (window, surface)
    }

    fn last_told(&self) -> Rect {
        *self.part.heard.of_x11.lies.last().unwrap()
    }
}

fn describe(window: &VdeX11WindowV1, serial: u32, lies: Rect, manners: Manner) {
    window.drawn_on(serial, 0);
    window.title("Old".to_owned());
    window.app("old".to_owned());
    window.manners(manners);
    window.lies(
        lies.origin.x,
        lies.origin.y,
        lies.size.width,
        lies.size.height,
    );
    window.done();
}

#[test]
fn a_window_of_x11_meets_its_picture_whichever_of_both_comes_first() {
    for window_is_first in [true, false] {
        let mut old = Old::new();
        let lies = Rect::new(0, 0, 300, 200);

        let _window = window_is_first.then(|| old.told_of(SERIAL, lies, Manner::empty()));

        old.talk();

        let surface = old.drawn(SERIAL);

        old.shows(&surface, 300, 200);
        old.talk();

        assert_eq!(old.desk.sizes().is_empty(), !window_is_first);

        let _window = (!window_is_first).then(|| old.told_of(SERIAL, lies, Manner::empty()));

        old.talk();

        assert_eq!(old.desk.sizes(), [(300, 200)]);

        let area = old.desk.areas()[0];

        assert_eq!(old.last_told().origin, area.origin);
        assert_eq!(
            old.part.heard.of_x11.states.last(),
            Some(&State::Focused),
            "the only window has the keys"
        );
    }
}

#[test]
fn a_window_of_x11_is_as_large_as_it_was_once_it_no_longer_fills_the_desk() {
    let mut old = Old::with_bars();

    let bar = old.part.heard.of_x11.bar as i32;

    assert!(bar > 0);

    let (window, surface) = old.opened(Rect::new(0, 0, 300, 200), Manner::empty());
    let before = old.desk.areas()[0];

    window.wants(State::Maximized, 1);
    old.talk();

    assert_eq!(old.last_told(), Rect::new(0, bar, 1000, 800 - bar));

    old.shows(&surface, 1000, 800 - bar);
    old.talk();

    assert_eq!(old.desk.areas(), [Rect::new(0, bar, 1000, 800 - bar)]);

    window.wants(State::Maximized, 0);
    old.talk();

    assert_eq!(old.last_told(), before);

    old.shows(&surface, 1000, 800 - bar);
    old.talk();
    old.shows(&surface, 300, 200);
    old.talk();

    assert_eq!(old.desk.areas(), [before]);
}

#[test]
fn a_loose_window_of_x11_lies_where_it_says_above_the_others_and_never_has_the_keys() {
    let mut old = Old::new();

    let (_window, _surface) = old.opened(Rect::new(0, 0, 300, 200), Manner::empty());

    let states = old.part.heard.of_x11.states.len();
    let menu = old.manager.get_loose(&old.part.handle, ());

    describe(
        &menu,
        SERIAL + 1,
        Rect::new(410, 330, 80, 120),
        Manner::empty(),
    );

    let surface = old.drawn(SERIAL + 1);

    old.shows(&surface, 80, 120);
    old.talk();

    assert_eq!(old.desk.areas().last(), Some(&Rect::new(410, 330, 80, 120)));
    assert_eq!(old.part.heard.of_x11.states.len(), states);

    menu.lies(20, 30, 80, 120);
    menu.done();
    old.talk();

    assert_eq!(old.desk.areas().last(), Some(&Rect::new(20, 30, 80, 120)));

    menu.destroy();
    old.talk();

    assert_eq!(old.desk.sizes(), [(300, 200)]);
}

#[test]
fn a_bare_window_of_x11_as_large_as_the_screen_fills_it_as_old_games_do() {
    let mut old = Old::with_bars();

    old.opened(Rect::new(0, 0, 1000, 800), Manner::Bare);

    assert_eq!(old.desk.areas(), [Rect::new(0, 0, 1000, 800)]);
    assert!(
        old.part
            .heard
            .of_x11
            .states
            .last()
            .unwrap()
            .contains(State::Fullscreen)
    );
}

#[test]
fn a_window_of_x11_with_a_shadow_of_its_own_lies_within_it() {
    let mut old = Old::new();

    let window = old.told_of(SERIAL, Rect::new(0, 0, 320, 230), Manner::Bare);

    window.margins(10, 10, 10, 20);
    window.done();

    let surface = old.drawn(SERIAL);

    old.shows(&surface, 320, 230);
    old.talk();
    window.wants(State::Maximized, 1);
    old.talk();

    assert_eq!(old.last_told(), Rect::new(-10, -10, 1020, 830));
}

#[test]
fn the_x_server_is_turned_out_with_its_windows_once_nobody_manages_them() {
    let mut old = Old::new();

    old.opened(Rect::new(0, 0, 300, 200), Manner::empty());
    drop(old.part);
    old.desk.is_heard_by(&mut old.server);

    assert!(!old.desk.is_heard_by(&mut old.server) || old.desk.areas().is_empty());
    assert!(old.desk.areas().is_empty());
}

#[test]
fn nobody_but_the_x_server_says_what_a_window_of_x11_is_drawn_on() {
    let mut desk = Desk::new();

    let mut program = desk.let_in(Guest::X11);

    let surface = program.surface();
    let shell: XwaylandShellV1 = program.global();

    let _raw = shell.get_xwayland_surface(&surface, &program.handle, ());

    assert!(!desk.is_heard_by(&mut program));
    assert_eq!(
        program.fault().unwrap().0,
        XwaylandShellV1::interface().name
    );
}

fn modes(program: &Program) -> Vec<&str> {
    program
        .heard
        .screens
        .iter()
        .map(String::as_str)
        .filter(|said| said.contains('@'))
        .collect()
}

#[test]
fn the_x_server_is_told_of_a_scaled_screen_in_pixels_and_other_programs_in_lengths() {
    let mut old = Old::on_a_screen_scaled(2.0);
    let mut new = old.desk.enter();

    for program in [&mut old.server, &mut new] {
        let output: WlOutput = program.global();
        let manager: ZxdgOutputManagerV1 = program.global();

        manager.get_xdg_output(&output, &program.handle, ());
        old.desk.talk(program);
    }

    assert_eq!(old.server.heard.of_x11.screen_scales, [1]);
    assert_eq!(new.heard.of_x11.screen_scales, [2]);
    assert_eq!(old.server.heard.logical, [(1000, 800)]);
    assert_eq!(new.heard.logical, [(500, 400)]);
    assert_eq!(modes(&old.server), ["1000x800@100000"]);
    assert_eq!(old.part.heard.of_x11.densities, [240]);
}

#[test]
fn a_window_of_x11_is_told_places_and_sizes_in_pixels_and_never_one_smaller_than_it_chose() {
    let mut old = Old::on_a_screen_scaled(2.0);

    let (_window, surface) = old.opened(Rect::new(0, 0, 601, 401), Manner::empty());
    let area = old.desk.areas()[0];

    assert_eq!(
        area.size,
        Size {
            width: 301,
            height: 201
        }
    );
    assert_eq!(
        old.last_told(),
        Rect::new(2 * area.origin.x, 2 * area.origin.y, 602, 402)
    );

    old.shows(&surface, 602, 402);
    old.talk();

    assert_eq!(old.desk.areas(), [area]);

    old.desk.shell.tell_x11_where_windows_lie();
    old.talk();

    assert_eq!(
        old.part.heard.of_x11.free.last(),
        Some(&Rect::new(0, 0, 1000, 800))
    );
}

#[test]
fn the_pointer_and_what_takes_it_are_told_in_the_pixels_of_the_x_server() {
    let mut old = Old::on_a_screen_scaled(2.0);
    let (_keyboard, _pointer) = old.server.seat();

    let (_window, surface) = old.opened(Rect::new(0, 0, 600, 400), Manner::empty());
    let area = old.desk.areas()[0];
    let region = old
        .server
        .global::<WlCompositor>()
        .create_region(&old.server.handle, ());

    region.add(0, 0, 100, 400);
    surface.set_input_region(Some(&region));
    surface.commit();
    old.talk();

    old.desk.point_at(area.origin.x + 20, area.origin.y + 30);
    old.talk();

    assert!(
        old.server
            .heard
            .pointed
            .contains(&Pointed::Enter { x: 40.0, y: 60.0 }),
        "{:?}",
        old.server.heard.pointed
    );

    old.desk.point_at(area.origin.x + 60, area.origin.y + 30);
    old.talk();

    assert_eq!(old.server.heard.pointed.last(), Some(&Pointed::Leave));
}

#[test]
fn a_menu_of_x11_below_the_pointer_is_entered_only_once_the_button_was_heard() {
    let mut old = Old::new();
    let (_keyboard, _pointer) = old.server.seat();

    let (_window, _surface) = old.opened(Rect::new(0, 0, 300, 200), Manner::empty());
    let area = old.desk.areas()[0];

    old.desk.point_at(area.origin.x + 50, area.origin.y + 50);
    old.desk.press(LEFT);

    let menu = old.manager.get_loose(&old.part.handle, ());
    let over_the_window = Rect::new(area.origin.x + 10, area.origin.y + 10, 80, 120);

    describe(&menu, SERIAL + 1, over_the_window, Manner::empty());

    let surface = old.drawn(SERIAL + 1);

    old.shows(&surface, 80, 120);
    old.talk();
    old.desk.release(LEFT);
    old.talk();

    assert!(matches!(
        old.server.heard.pointed.last(),
        Some(Pointed::Button { .. })
    ));

    old.desk
        .shell
        .time_is(old.desk.shell.has_to_look_at().unwrap());
    old.talk();

    assert!(
        old.server
            .heard
            .pointed
            .contains(&Pointed::Enter { x: 40.0, y: 40.0 }),
        "{:?}",
        old.server.heard.pointed
    );
}

#[test]
fn a_menu_of_x11_is_drawn_pixel_for_pixel_on_its_screen_and_smaller_on_a_thinner_one() {
    let mut old = Old::on_a_screen_scaled(2.0);
    let menu = old.manager.get_loose(&old.part.handle, ());

    describe(&menu, SERIAL, Rect::new(801, 601, 81, 121), Manner::empty());

    let surface = old.drawn(SERIAL);

    old.shows(&surface, 81, 121);
    old.talk();

    let area = old.desk.areas()[0];
    let shown = old.surface_of_the_picture();
    let two = Scale::nearest(2.0).unwrap();

    assert_eq!(area, Rect::new(401, 301, 41, 61));
    assert_eq!(
        old.desk.shell.pixels_as_drawn(shown, area.size, two),
        Some(Size {
            width: 81,
            height: 121
        })
    );
    assert_eq!(
        old.desk.shell.pixels_as_drawn(shown, area.size, Scale::ONE),
        Some(Size {
            width: 41,
            height: 61
        })
    );
    assert_eq!(
        old.desk
            .shell
            .tip_as_drawn(shown, Point { x: 7, y: 9 }, two),
        Point { x: 7, y: 9 }
    );
}

#[test]
fn a_window_of_x11_keeps_its_size_on_the_desk_when_the_scale_changes() {
    let mut old = Old::new();
    let _output: WlOutput = old.server.global();

    let (_window, surface) = old.opened(Rect::new(0, 0, 300, 200), Manner::empty());
    let before = old.desk.areas()[0];

    old.desk.shell.show_on(vec![screen("DP-1", 1.5)]);
    old.talk();

    assert_eq!(old.part.heard.of_x11.densities, [120, 180]);
    assert_eq!(
        old.last_told().size,
        Size {
            width: 450,
            height: 300
        }
    );
    assert_eq!(modes(&old.server).last(), Some(&"1001x801@100000"));

    old.shows(&surface, 450, 300);
    old.talk();

    assert_eq!(old.desk.areas()[0].size, before.size);
}

#[test]
fn a_window_of_x11_is_stretched_where_the_settings_ask_for_it() {
    let mut old = Old::on_a_screen_scaled(2.0);
    let _output: WlOutput = old.server.global();

    let (_window, surface) = old.opened(Rect::new(0, 0, 600, 400), Manner::empty());

    old.desk.shell.sharpens_x11(false);
    old.talk();

    assert_eq!(old.part.heard.of_x11.densities, [240, 120]);
    assert_eq!(
        old.last_told().size,
        Size {
            width: 300,
            height: 200
        }
    );
    assert_eq!(modes(&old.server).last(), Some(&"500x400@100000"));

    old.shows(&surface, 300, 200);
    old.talk();

    assert_eq!(old.desk.sizes(), [(300, 200)]);
}

#[test]
fn what_a_program_of_wayland_shows_and_hears_is_untouched_by_the_density() {
    let mut old = Old::on_a_screen_scaled(2.0);
    let mut new = old.desk.enter();
    let surface = new.surface();

    old.desk.talk(&mut new);

    assert_eq!(
        old.desk
            .shell
            .surfaces
            .values()
            .filter(|known| known.density != Density::ONE)
            .count(),
        0
    );

    drop(surface);
}

#[test]
fn a_window_of_x11_that_leaves_a_ping_unanswered_is_hung_alone_until_it_answers() {
    let mut old = Old::new();
    let mut panel = watching(&mut old.desk);

    let (first, _first) = old.opened(Rect::new(0, 0, 300, 200), Manner::empty());

    old.desk.shell.time_is(Duration::from_secs(1));
    old.desk.shell.hear(
        Input::Key {
            code: LETTER,
            is_pressed: true,
        },
        Duration::from_secs(1),
    );
    old.talk();

    let serial = *old.part.heard.of_x11.pings.last().unwrap();

    old.told_of(SERIAL + 1, Rect::new(0, 0, 100, 100), Manner::empty());

    let second = old.drawn(SERIAL + 1);

    old.shows(&second, 100, 100);
    old.talk();
    old.desk.shell.time_is(Duration::from_secs(20));
    old.talk();
    old.desk.talk(&mut panel);

    assert_eq!(
        are_hung(&panel).iter().filter(|is_hung| **is_hung).count(),
        1
    );

    first.pong(serial);
    old.talk();
    old.desk.talk(&mut panel);

    assert!(!are_hung(&panel).contains(&true));
}

#[test]
fn a_window_of_x11_that_is_ended_is_ended_by_who_manages_it_and_not_by_the_desktop() {
    let mut old = Old::new();

    let (_window, _surface) = old.opened(Rect::new(0, 0, 300, 200), Manner::empty());
    let window = old.desk.shell.desktop.focused().unwrap().id;

    old.desk.shell.end(window);
    old.talk();

    assert_eq!(old.part.heard.of_x11.ends, 1);
    assert_eq!(old.desk.sizes(), [(300, 200)]);
}

#[test]
fn a_grab_of_the_focused_x11_window_takes_all_keys_until_the_person_wants_them_back() {
    let mut old = Old::new();

    let (_window, surface) = old.opened(Rect::new(0, 0, 300, 200), Manner::empty());

    assert!(!old.desk.shell.takes_all_keys());

    let grab = old.grabs(&surface);

    old.talk();

    assert!(old.desk.shell.takes_all_keys());

    old.desk.shell.hear_the_shortcuts_again();

    assert!(!old.desk.shell.takes_all_keys());

    let again = old.grabs(&surface);

    grab.destroy();
    old.talk();

    assert!(old.desk.shell.takes_all_keys());

    again.destroy();
    old.talk();

    assert!(!old.desk.shell.takes_all_keys());
}

#[test]
fn a_grab_of_a_menu_of_x11_leaves_the_keys_of_the_desktop_alone() {
    let mut old = Old::new();

    let (_window, _surface) = old.opened(Rect::new(0, 0, 300, 200), Manner::empty());
    let menu = old.manager.get_loose(&old.part.handle, ());

    describe(
        &menu,
        SERIAL + 1,
        Rect::new(10, 10, 80, 120),
        Manner::empty(),
    );

    let surface = old.drawn(SERIAL + 1);

    old.shows(&surface, 80, 120);

    let _grab = old.grabs(&surface);

    old.talk();

    assert!(!old.desk.shell.takes_all_keys());
}

#[test]
fn only_the_x_server_can_grab_the_keys() {
    let mut old = Old::new();
    let new = old.desk.enter();

    let is_offered = |program: &Program| {
        program.heard.globals.iter().any(|(_, interface, _)| {
            interface == ZwpXwaylandKeyboardGrabManagerV1::interface().name
        })
    };

    assert!(is_offered(&old.server));
    assert!(!is_offered(&new));
}
