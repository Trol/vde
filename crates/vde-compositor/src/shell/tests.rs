use std::{
    fs::File,
    os::{
        fd::{AsFd, OwnedFd},
        unix::{fs::FileExt, net::UnixStream},
    },
    sync::Arc,
    time::Duration,
};

use rustix::fs::{MemfdFlags, memfd_create};
use vde_core::{Rect, Size};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop,
    protocol::{
        wl_buffer::{self, WlBuffer},
        wl_callback::{self, WlCallback},
        wl_compositor::WlCompositor,
        wl_output::{self, WlOutput},
        wl_registry::{self, WlRegistry},
        wl_shm::{Format, WlShm},
        wl_shm_pool::WlShmPool,
        wl_subcompositor::WlSubcompositor,
        wl_subsurface::WlSubsurface,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, State, XdgToplevel},
    xdg_wm_base::XdgWmBase,
};
use wayland_server::{Display, backend::ClientData};

use super::{Placed, Shell, Shown, answer};

const PIXEL: [u8; 4] = [1, 2, 3, 4];

type Breaks = fn(&Program);

struct Nobody;

impl ClientData for Nobody {}

#[derive(Default)]
struct Heard {
    globals: Vec<(u32, String, u32)>,
    configured: Vec<(i32, i32, Vec<State>)>,
    serial: Option<u32>,
    released: usize,
    done: Vec<u32>,
    screens: Vec<String>,
}

struct Desk {
    display: Display<Shell>,
    shell: Shell,
}

struct Program {
    queue: EventQueue<Heard>,
    handle: QueueHandle<Heard>,
    connection: Connection,
    registry: WlRegistry,
    heard: Heard,
}

struct Pane {
    surface: WlSurface,
    shell: XdgSurface,
    toplevel: XdgToplevel,
}

impl Desk {
    fn new() -> Self {
        let display = Display::new().unwrap();
        let mut shell = Shell::new(display.handle());

        shell.show_on(vec![Shown {
            name: "DP-1".to_owned(),
            model: None,
            size: Size {
                width: 1000,
                height: 800,
            },
            period: Duration::from_millis(10),
        }]);
        Self { display, shell }
    }

    fn enter(&mut self) -> Program {
        let (ours, theirs) = UnixStream::pair().unwrap();

        self.display
            .handle()
            .insert_client(ours, Arc::new(Nobody))
            .unwrap();

        let connection = Connection::from_socket(theirs).unwrap();
        let queue = connection.new_event_queue();
        let handle = queue.handle();
        let registry = connection.display().get_registry(&handle, ());
        let mut program = Program {
            queue,
            handle,
            connection,
            registry,
            heard: Heard::default(),
        };

        self.talk(&mut program);
        program
    }

    fn talk(&mut self, program: &mut Program) {
        assert!(self.is_heard_by(program), "{:?}", program.fault());
    }

    fn is_heard_by(&mut self, program: &mut Program) -> bool {
        for _ in 0..3 {
            let _ = program.connection.flush();

            self.display.dispatch_clients(&mut self.shell).unwrap();
            self.display.flush_clients().unwrap();

            if let Some(guard) = program.queue.prepare_read() {
                let _ = guard.read();
            }

            if program.queue.dispatch_pending(&mut program.heard).is_err() {
                return false;
            }
        }

        program.fault().is_none()
    }

    fn sizes(&self) -> Vec<(i32, i32)> {
        self.areas()
            .iter()
            .map(|area| (area.size.width, area.size.height))
            .collect()
    }

    fn areas(&self) -> Vec<Rect> {
        self.shell
            .placed()
            .iter()
            .map(|Placed { area, .. }| *area)
            .collect()
    }
}

impl Program {
    fn fault(&self) -> Option<(String, u32)> {
        self.connection
            .protocol_error()
            .map(|error| (error.object_interface, error.code))
    }

    fn global<I: Proxy + 'static>(&self) -> I
    where
        Heard: Dispatch<I, ()>,
    {
        let (name, _, version) = self
            .heard
            .globals
            .iter()
            .find(|(_, interface, _)| interface == I::interface().name)
            .unwrap();

        self.registry.bind(*name, *version, &self.handle, ())
    }

    fn surface(&self) -> WlSurface {
        self.global::<WlCompositor>()
            .create_surface(&self.handle, ())
    }

    fn memory(length: usize) -> OwnedFd {
        let memory = File::from(memfd_create("vde", MemfdFlags::CLOEXEC).unwrap());

        memory.write_all_at(&PIXEL.repeat(length / 4), 0).unwrap();
        memory.into()
    }

    fn buffer(&self, width: i32, height: i32) -> WlBuffer {
        let length = width * height * 4;
        let pool = self.global::<WlShm>().create_pool(
            Self::memory(length as usize).as_fd(),
            length,
            &self.handle,
            (),
        );

        pool.create_buffer(
            0,
            width,
            height,
            width * 4,
            Format::Argb8888,
            &self.handle,
            (),
        )
    }

    fn pane(&self) -> Pane {
        let surface = self.surface();
        let shell = self
            .global::<XdgWmBase>()
            .get_xdg_surface(&surface, &self.handle, ());
        let toplevel = shell.get_toplevel(&self.handle, ());

        surface.commit();
        Pane {
            surface,
            shell,
            toplevel,
        }
    }

    fn accept(&self, pane: &Pane) {
        pane.shell.ack_configure(self.heard.serial.unwrap());
    }

    fn show(&self, pane: &Pane, width: i32, height: i32) {
        self.accept(pane);
        pane.surface.attach(Some(&self.buffer(width, height)), 0, 0);
        pane.surface.commit();
    }

    fn opened(&mut self, desk: &mut Desk, width: i32, height: i32) -> Pane {
        let pane = self.pane();

        desk.talk(self);
        self.show(&pane, width, height);
        desk.talk(self);
        pane
    }
}

impl Dispatch<WlRegistry, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &WlRegistry,
        event: wl_registry::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => heard.globals.push((name, interface, version)),
            wl_registry::Event::GlobalRemove { name } => {
                heard.globals.retain(|(known, ..)| *known != name);
            }
            _ => {}
        }
    }
}

impl Dispatch<XdgSurface, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &XdgSurface,
        event: xdg_surface::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            heard.serial = Some(serial);
        }
    }
}

impl Dispatch<XdgToplevel, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &XdgToplevel,
        event: xdg_toplevel::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_toplevel::Event::Configure {
            width,
            height,
            states,
        } = event
        {
            let states = states
                .as_chunks::<4>()
                .0
                .iter()
                .filter_map(|state| State::try_from(u32::from_ne_bytes(*state)).ok())
                .collect();

            heard.configured.push((width, height, states));
        }
    }
}

impl Dispatch<WlBuffer, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &WlBuffer,
        event: wl_buffer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, wl_buffer::Event::Release) {
            heard.released += 1;
        }
    }
}

impl Dispatch<WlCallback, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { callback_data } = event {
            heard.done.push(callback_data);
        }
    }
}

impl Dispatch<WlOutput, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &WlOutput,
        event: wl_output::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_output::Event::Name { name } => heard.screens.push(name),
            wl_output::Event::Mode {
                flags: WEnum::Value(_),
                width,
                height,
                refresh,
            } => heard.screens.push(format!("{width}x{height}@{refresh}")),
            _ => {}
        }
    }
}

delegate_noop!(Heard: WlCompositor);
delegate_noop!(Heard: WlSubcompositor);
delegate_noop!(Heard: WlSubsurface);
delegate_noop!(Heard: WlShmPool);
delegate_noop!(Heard: ignore WlShm);
delegate_noop!(Heard: ignore WlSurface);
delegate_noop!(Heard: ignore XdgWmBase);

#[test]
fn a_window_is_told_its_state_and_then_shown_in_the_middle() {
    let mut desk = Desk::new();
    let mut program = desk.enter();

    let pane = program.pane();
    desk.talk(&mut program);

    assert_eq!(program.heard.configured, [(0, 0, vec![])]);
    assert_eq!(desk.areas(), []);

    program.show(&pane, 200, 100);
    desk.talk(&mut program);

    assert_eq!(desk.areas(), [Rect::new(400, 350, 200, 100)]);
    assert_eq!(
        program.heard.configured[1..],
        [(200, 100, vec![State::Activated])]
    );
    assert!(desk.shell.was_stale());
}

#[test]
fn a_picture_is_read_once_and_its_buffer_given_back() {
    let mut desk = Desk::new();
    let mut program = desk.enter();
    let _pane = program.opened(&mut desk, 4, 2);

    let unread = desk.shell.unread();
    let mut read = vec![0; 4 * 2 * 4];

    unread[0].1.buffer.read(&mut read).unwrap();

    assert_eq!(read, PIXEL.repeat(8));
    assert_eq!(program.heard.released, 0);

    drop(unread);
    desk.talk(&mut program);

    assert_eq!(program.heard.released, 1);
    assert!(desk.shell.unread().is_empty());
}

#[test]
fn memory_taken_away_by_its_program_is_an_error_and_no_crash() {
    let mut desk = Desk::new();
    let mut program = desk.enter();
    let pane = program.pane();

    desk.talk(&mut program);
    program.accept(&pane);

    let memory = Program::memory(64);
    let pool = program
        .global::<WlShm>()
        .create_pool(memory.as_fd(), 64, &program.handle, ());
    let buffer = pool.create_buffer(0, 4, 4, 16, Format::Xrgb8888, &program.handle, ());

    pane.surface.attach(Some(&buffer), 0, 0);
    pane.surface.commit();
    desk.talk(&mut program);
    File::from(memory).set_len(0).unwrap();

    assert!(desk.shell.unread()[0].1.buffer.read(&mut [0; 64]).is_err());
}

#[test]
fn a_frame_is_answered_when_it_was_shown() {
    let mut desk = Desk::new();
    let mut program = desk.enter();
    let pane = program.opened(&mut desk, 4, 4);

    pane.surface.frame(&program.handle, ());
    desk.talk(&mut program);
    assert!(desk.shell.callbacks().is_empty());

    pane.surface.commit();
    desk.talk(&mut program);
    answer(desk.shell.callbacks(), Duration::from_millis(1234));
    desk.talk(&mut program);

    assert_eq!(program.heard.done, [1234]);
}

#[test]
fn a_window_without_a_picture_or_a_program_is_gone() {
    let mut desk = Desk::new();
    let mut stays = desk.enter();
    let mut goes = desk.enter();
    let _stays = stays.opened(&mut desk, 10, 10);
    let pane = goes.opened(&mut desk, 20, 20);

    assert_eq!(desk.sizes(), [(10, 10), (20, 20)]);

    pane.surface.attach(None, 0, 0);
    pane.surface.commit();
    desk.talk(&mut goes);
    assert_eq!(desk.sizes(), [(10, 10)]);

    pane.surface.commit();
    desk.talk(&mut goes);
    goes.show(&pane, 30, 30);
    desk.talk(&mut goes);
    assert_eq!(desk.sizes(), [(10, 10), (30, 30)]);

    desk.shell.forgotten();
    drop((goes, pane));
    desk.talk(&mut stays);

    assert_eq!(desk.sizes(), [(10, 10)]);
    assert_eq!(desk.shell.forgotten().len(), 1);
    assert_eq!(
        stays.heard.configured.last(),
        Some(&(10, 10, vec![State::Activated]))
    );
}

#[test]
fn a_window_fills_the_screen_and_goes_back_to_the_size_it_had() {
    let mut desk = Desk::new();
    let mut program = desk.enter();
    let pane = program.opened(&mut desk, 200, 100);

    pane.toplevel.set_maximized();
    desk.talk(&mut program);

    assert_eq!(
        program.heard.configured.last(),
        Some(&(1000, 800, vec![State::Activated, State::Maximized]))
    );

    program.show(&pane, 1000, 800);
    desk.talk(&mut program);
    assert_eq!(desk.areas(), [Rect::new(0, 0, 1000, 800)]);

    pane.toplevel.unset_maximized();
    desk.talk(&mut program);
    assert_eq!(
        program.heard.configured.last(),
        Some(&(200, 100, vec![State::Activated]))
    );

    program.show(&pane, 200, 100);
    desk.talk(&mut program);
    assert_eq!(desk.areas(), [Rect::new(400, 350, 200, 100)]);
}

#[test]
fn a_shadow_outside_the_window_is_not_counted_to_it() {
    let mut desk = Desk::new();
    let mut program = desk.enter();
    let pane = program.pane();

    desk.talk(&mut program);
    pane.shell.set_window_geometry(10, 20, 100, 100);
    program.show(&pane, 140, 140);
    desk.talk(&mut program);

    assert_eq!(desk.areas(), [Rect::new(440, 330, 140, 140)]);
}

#[test]
fn a_part_moves_with_its_window_and_waits_for_it() {
    let mut desk = Desk::new();
    let mut program = desk.enter();
    let pane = program.opened(&mut desk, 200, 100);
    let part = program.surface();
    let place = program.global::<WlSubcompositor>().get_subsurface(
        &part,
        &pane.surface,
        &program.handle,
        (),
    );

    place.set_position(-5, 10);
    part.attach(Some(&program.buffer(20, 20)), 0, 0);
    part.commit();
    desk.talk(&mut program);
    assert_eq!(desk.sizes(), [(200, 100)]);

    pane.surface.commit();
    desk.talk(&mut program);
    assert_eq!(
        desk.areas(),
        [Rect::new(400, 350, 200, 100), Rect::new(395, 360, 20, 20)]
    );

    place.place_below(&pane.surface);
    pane.surface.commit();
    desk.talk(&mut program);
    assert_eq!(desk.sizes(), [(20, 20), (200, 100)]);

    place.set_desync();
    part.attach(Some(&program.buffer(30, 30)), 0, 0);
    part.commit();
    desk.talk(&mut program);
    assert_eq!(desk.sizes(), [(30, 30), (200, 100)]);

    place.destroy();
    desk.talk(&mut program);
    assert_eq!(desk.sizes(), [(200, 100)]);
}

#[test]
fn a_program_that_breaks_the_rules_is_cut_off_and_the_others_are_not() {
    let breaks: [(&str, Breaks); 6] = [
        ("xdg_surface", |program| {
            let pane = program.pane();

            pane.surface.attach(Some(&program.buffer(4, 4)), 0, 0);
            pane.surface.commit();
        }),
        ("xdg_surface", |program| {
            program.pane().shell.ack_configure(4321);
        }),
        ("wl_shm_pool", |program| {
            let pool = program.global::<WlShm>().create_pool(
                Program::memory(64).as_fd(),
                64,
                &program.handle,
                (),
            );

            pool.create_buffer(4, 4, 4, 16, Format::Argb8888, &program.handle, ());
        }),
        ("wl_shm_pool", |program| {
            let pool = program.global::<WlShm>().create_pool(
                Program::memory(64).as_fd(),
                i32::MAX,
                &program.handle,
                (),
            );

            pool.create_buffer(
                0,
                i32::MAX,
                i32::MAX,
                i32::MAX,
                Format::Argb8888,
                &program.handle,
                (),
            );
        }),
        ("wl_subcompositor", |program| {
            let surface = program.surface();

            program.global::<WlSubcompositor>().get_subsurface(
                &surface,
                &surface,
                &program.handle,
                (),
            );
        }),
        ("wl_surface", |program| {
            program.surface().set_buffer_scale(0);
        }),
    ];

    let mut desk = Desk::new();
    let mut stays = desk.enter();
    let _pane = stays.opened(&mut desk, 10, 10);

    for (object, breaks) in breaks {
        let mut program = desk.enter();

        breaks(&program);

        assert!(!desk.is_heard_by(&mut program), "{object}");
        assert_eq!(
            program.fault().map(|(object, _)| object),
            Some(object.to_owned())
        );
        desk.talk(&mut stays);
        assert_eq!(desk.sizes(), [(10, 10)]);
    }
}

#[test]
fn a_screen_is_told_and_its_loss_too() {
    let mut desk = Desk::new();
    let mut program = desk.enter();
    let _output: WlOutput = program.global();

    desk.talk(&mut program);
    assert_eq!(program.heard.screens, ["1000x800@100000", "DP-1"]);

    desk.shell.show_on(Vec::new());
    desk.talk(&mut program);

    assert!(
        !program
            .heard
            .globals
            .iter()
            .any(|(_, interface, _)| interface == WlOutput::interface().name)
    );
}
