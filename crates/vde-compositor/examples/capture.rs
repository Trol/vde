use std::{
    collections::HashSet,
    env,
    error::Error,
    fs::{self, File},
    os::{fd::AsFd, unix::fs::FileExt},
};

use rustix::fs::{MemfdFlags, memfd_create};
use vde_color::{Described, Display, Stored};
use vde_core::{DmaBuf, Rect, Seen, Size};
use vde_render::{Half, Image, Onto, Renderer, Scene};
use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, delegate_noop,
    globals::{GlobalList, GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer::WlBuffer,
        wl_output::WlOutput,
        wl_registry::{self, WlRegistry},
        wl_shm::{Format, WlShm},
        wl_shm_pool::WlShmPool,
    },
};
use wayland_protocols::{
    ext::{
        image_capture_source::v1::client::{
            ext_image_capture_source_v1::ExtImageCaptureSourceV1,
            ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1,
        },
        image_copy_capture::v1::client::{
            ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1},
            ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
            ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
        },
    },
    wp::linux_dmabuf::zv1::client::{
        zwp_linux_buffer_params_v1::{Flags, ZwpLinuxBufferParamsV1},
        zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
    },
};

const BYTES_OF_A_PIXEL: usize = 4;

type Done = Result<(), Box<dyn Error>>;

#[derive(Default)]
struct Heard {
    size: Size,
    modifiers: Vec<u64>,
    is_all_said: bool,
    is_ready: bool,
    has_failed: bool,
}

struct Taker {
    globals: GlobalList,
    queue: EventQueue<Heard>,
    heard: Heard,
}

impl Dispatch<WlRegistry, GlobalListContents> for Heard {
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

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_session_v1::Event;

        match event {
            Event::BufferSize { width, height } => {
                heard.size = Size {
                    width: width as i32,
                    height: height as i32,
                };
            }

            Event::DmabufFormat { format, modifiers } if format == DmaBuf::XRGB8888 => {
                heard.modifiers = modifiers
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .map(|modifier| u64::from_ne_bytes(*modifier))
                    .collect();
            }

            Event::Done => heard.is_all_said = true,
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_image_copy_capture_frame_v1::Event::Ready => heard.is_ready = true,
            ext_image_copy_capture_frame_v1::Event::Failed { .. } => heard.has_failed = true,
            _ => {}
        }
    }
}

delegate_noop!(Heard: ignore WlOutput);
delegate_noop!(Heard: ignore WlShm);
delegate_noop!(Heard: ignore WlBuffer);
delegate_noop!(Heard: ignore ZwpLinuxDmabufV1);
delegate_noop!(Heard: ignore ZwpLinuxBufferParamsV1);
delegate_noop!(Heard: WlShmPool);
delegate_noop!(Heard: ExtImageCaptureSourceV1);
delegate_noop!(Heard: ExtImageCopyCaptureManagerV1);
delegate_noop!(Heard: ExtOutputImageCaptureSourceManagerV1);

impl Taker {
    fn until(&mut self, is_so: impl Fn(&Heard) -> bool) -> Done {
        while !is_so(&self.heard) {
            if self.heard.has_failed {
                return Err("the compositor took no picture".into());
            }

            self.queue.blocking_dispatch(&mut self.heard)?;
        }

        Ok(())
    }

    fn capture(&mut self, session: &ExtImageCopyCaptureSessionV1, buffer: &WlBuffer) -> Done {
        let frame = session.create_frame(&self.queue.handle(), ());

        frame.attach_buffer(buffer);
        frame.capture();
        self.until(|heard| heard.is_ready)
    }

    fn written(
        &mut self,
        session: &ExtImageCopyCaptureSessionV1,
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        let Size { width, height } = self.heard.size;
        let handle = self.queue.handle();

        let length = width as usize * height as usize * BYTES_OF_A_PIXEL;
        let memory = File::from(memfd_create("capture", MemfdFlags::CLOEXEC)?);

        memory.set_len(length as u64)?;

        let shm: WlShm = self.globals.bind(&handle, 1..=1, ())?;
        let pool = shm.create_pool(memory.as_fd(), length as i32, &handle, ());
        let buffer = pool.create_buffer(
            0,
            width,
            height,
            width * BYTES_OF_A_PIXEL as i32,
            Format::Xrgb8888,
            &handle,
            (),
        );
        let mut pixels = vec![0; length];

        self.capture(session, &buffer)?;
        memory.read_exact_at(&mut pixels, 0)?;
        Ok(pixels)
    }

    fn drawn(&mut self, session: &ExtImageCopyCaptureSessionV1) -> Result<Vec<u8>, Box<dyn Error>> {
        let size = self.heard.size;
        let handle = self.queue.handle();
        let renderer = Renderer::open(None)?;

        let canvas = renderer.canvas(size, &self.heard.modifiers, &Display::SRGB)?;
        let memory = canvas.exported(Half::First)?;
        let maker: ZwpLinuxDmabufV1 = self.globals.bind(&handle, 3..=3, ())?;
        let parts = maker.create_params(&handle, ());

        for (at, plane) in memory.planes.iter().enumerate() {
            parts.add(
                memory.memory.as_fd(),
                at as u32,
                plane.offset,
                plane.stride,
                (memory.modifier >> 32) as u32,
                memory.modifier as u32,
            );
        }

        let buffer = parts.create_immed(
            size.width,
            size.height,
            memory.format,
            Flags::empty(),
            &handle,
            (),
        );

        self.capture(session, &buffer)?;

        let mut seen = renderer.canvas_to_read(Onto::plain(size), &Display::SRGB)?;
        let mut scene = Scene::default();

        scene.image(Image {
            area: Rect::new(0, 0, size.width, size.height),
            seen: Seen::WHOLE,
            picture: renderer.imported(&memory)?,
            opacity: 1.0,
            colours: Described::SRGB,
            stored: Stored::default(),
            is_opaque: false,
        });
        seen.draw_to_read(&scene)?;
        Ok(seen.read()?.ok_or("nothing was drawn")?.to_vec())
    }
}

fn main() -> Done {
    let ways: Vec<String> = env::args().skip(1).collect();
    let connection = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init::<Heard>(&connection)?;
    let handle = queue.handle();

    let output: WlOutput = globals.bind(&handle, 1..=1, ())?;
    let sources: ExtOutputImageCaptureSourceManagerV1 = globals.bind(&handle, 1..=1, ())?;
    let manager: ExtImageCopyCaptureManagerV1 = globals.bind(&handle, 1..=1, ())?;

    let source = sources.create_source(&output, &handle, ());
    let session = manager.create_session(&source, Options::PaintCursors, &handle, ());
    let mut taker = Taker {
        globals,
        queue,
        heard: Heard::default(),
    };

    taker.until(|heard| heard.is_all_said)?;

    let pixels = if ways.iter().any(|way| way == "gpu") {
        taker.drawn(&session)?
    } else {
        taker.written(&session)?
    };
    let Size { width, height } = taker.heard.size;
    let colours: HashSet<&[u8; BYTES_OF_A_PIXEL]> = pixels.as_chunks().0.iter().collect();

    if let Some(path) = ways.iter().find(|way| way.contains('/')) {
        let seen = pixels
            .as_chunks::<BYTES_OF_A_PIXEL>()
            .0
            .iter()
            .flat_map(|pixel| [pixel[2], pixel[1], pixel[0]]);

        fs::write(
            path,
            format!("P6 {width} {height} 255\n")
                .into_bytes()
                .into_iter()
                .chain(seen)
                .collect::<Vec<u8>>(),
        )?;
    }

    println!("captured {width}x{height} in {} colours", colours.len());
    Ok(())
}
