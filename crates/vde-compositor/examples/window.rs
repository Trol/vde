use std::{
    env,
    error::Error,
    fs::File,
    os::{fd::AsFd, unix::fs::FileExt},
};

use rustix::fs::{MemfdFlags, memfd_create};
use vde_color::Display;
use vde_core::{Rect, Rgba, Size};
use vde_render::{Canvas, Half, Quad, Renderer, Scene};
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum, delegate_noop,
    globals::{GlobalList, GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer::WlBuffer,
        wl_callback::{self, WlCallback},
        wl_compositor::WlCompositor,
        wl_keyboard::{self, KeyState, WlKeyboard},
        wl_pointer::{self, ButtonState, WlPointer},
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
        wl_shm::{Format, WlShm},
        wl_shm_pool::WlShmPool,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::{
    wp::linux_dmabuf::zv1::client::{
        zwp_linux_buffer_params_v1::{Flags, ZwpLinuxBufferParamsV1},
        zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
    },
    xdg::shell::client::{
        xdg_surface::{self, XdgSurface},
        xdg_toplevel::{self, XdgToplevel},
        xdg_wm_base::{self, XdgWmBase},
    },
};

const WIDTH: i32 = 480;
const HEIGHT: i32 = 300;
const ACCENT: [u8; 4] = [0xf7, 0xa2, 0x7a, 0xff];

struct Window {
    surface: WlSurface,
    buffer: WlBuffer,
    is_drawn: bool,
    is_closed: bool,
}

impl Dispatch<WlRegistry, GlobalListContents> for Window {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<XdgSurface, ()> for Window {
    fn event(
        window: &mut Self,
        shell: &XdgSurface,
        event: xdg_surface::Event,
        (): &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            shell.ack_configure(serial);

            if !window.is_drawn {
                window.is_drawn = true;
                window.surface.attach(Some(&window.buffer), 0, 0);
                window.surface.frame(queue, ());
            }

            window.surface.commit();
        }
    }
}

impl Dispatch<XdgToplevel, ()> for Window {
    fn event(
        window: &mut Self,
        _: &XdgToplevel,
        event: xdg_toplevel::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        window.is_closed |= matches!(event, xdg_toplevel::Event::Close);
    }
}

impl Dispatch<XdgWmBase, ()> for Window {
    fn event(
        _: &mut Self,
        shell: &XdgWmBase,
        event: xdg_wm_base::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            shell.pong(serial);
        }
    }
}

impl Dispatch<WlCallback, ()> for Window {
    fn event(
        _: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, wl_callback::Event::Done { .. }) {
            println!("shown");
        }
    }
}

impl Dispatch<WlKeyboard, ()> for Window {
    fn event(
        _: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Key {
            key,
            state: WEnum::Value(KeyState::Pressed),
            ..
        } = event
        {
            println!("key {key}");
        }
    }
}

impl Dispatch<WlPointer, ()> for Window {
    fn event(
        _: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_pointer::Event::Button {
            button,
            state: WEnum::Value(ButtonState::Pressed),
            ..
        } = event
        {
            println!("button {button}");
        }
    }
}

delegate_noop!(Window: WlCompositor);
delegate_noop!(Window: ignore WlSeat);
delegate_noop!(Window: WlShmPool);
delegate_noop!(Window: ignore WlShm);
delegate_noop!(Window: ignore WlBuffer);
delegate_noop!(Window: ignore WlSurface);

delegate_noop!(Window: ignore ZwpLinuxDmabufV1);
delegate_noop!(Window: ignore ZwpLinuxBufferParamsV1);

fn written(globals: &GlobalList, handle: &QueueHandle<Window>) -> Result<WlBuffer, Box<dyn Error>> {
    let shm: WlShm = globals.bind(handle, 1..=1, ())?;
    let memory = File::from(memfd_create("window", MemfdFlags::CLOEXEC)?);

    memory.write_all_at(&ACCENT.repeat((WIDTH * HEIGHT) as usize), 0)?;

    Ok(shm
        .create_pool(memory.as_fd(), WIDTH * HEIGHT * 4, handle, ())
        .create_buffer(0, WIDTH, HEIGHT, WIDTH * 4, Format::Xrgb8888, handle, ()))
}

fn drawn(
    globals: &GlobalList,
    handle: &QueueHandle<Window>,
) -> Result<(WlBuffer, Canvas), Box<dyn Error>> {
    let gpu: ZwpLinuxDmabufV1 = globals.bind(handle, 3..=5, ())?;
    let size = Size {
        width: WIDTH,
        height: HEIGHT,
    };
    let renderer = Renderer::open(None)?;

    let mut canvas = renderer.canvas(size, &renderer.modifiers(size)?, &Display::SRGB)?;
    let mut scene = Scene::default();
    let [blue, green, red, _] = ACCENT;

    scene.quad(Quad {
        area: Rect::new(0, 0, WIDTH, HEIGHT),
        colour: Rgba::opaque(red, green, blue),
        corner: 0,
    });
    canvas.draw(&scene, Half::First)?;

    let picture = canvas.exported(Half::First)?;
    let params = gpu.create_params(handle, ());

    for (at, plane) in (0..).zip(&picture.planes) {
        params.add(
            picture.memory.as_fd(),
            at,
            plane.offset,
            plane.stride,
            (picture.modifier >> 32) as u32,
            picture.modifier as u32,
        );
    }

    let buffer = params.create_immed(WIDTH, HEIGHT, picture.format, Flags::empty(), handle, ());

    Ok((buffer, canvas))
}

fn main() -> Result<(), Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<Window>(&connection)?;
    let handle = queue.handle();

    let compositor: WlCompositor = globals.bind(&handle, 1..=6, ())?;
    let shell: XdgWmBase = globals.bind(&handle, 1..=5, ())?;

    let seat: WlSeat = globals.bind(&handle, 1..=5, ())?;

    seat.get_keyboard(&handle, ());
    seat.get_pointer(&handle, ());

    let (buffer, _canvas) = if env::args().any(|word| word == "gpu") {
        let (buffer, canvas) = drawn(&globals, &handle)?;

        (buffer, Some(canvas))
    } else {
        (written(&globals, &handle)?, None)
    };
    let surface = compositor.create_surface(&handle, ());
    let toplevel = shell
        .get_xdg_surface(&surface, &handle, ())
        .get_toplevel(&handle, ());

    toplevel.set_title("A window".to_owned());
    surface.commit();

    let mut window = Window {
        surface,
        buffer,
        is_drawn: false,
        is_closed: false,
    };

    while !window.is_closed {
        queue.blocking_dispatch(&mut window)?;
    }

    Ok(())
}
