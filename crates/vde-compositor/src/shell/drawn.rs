use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    io::{self, Seek, SeekFrom},
    os::{
        fd::{AsFd, OwnedFd},
        unix::fs::FileExt,
    },
    sync::Arc,
};

use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, fstat, makedev, memfd_create};
use vde_core::{DeviceNumber, DmaBuf, Layout, PlaneLayout, Size};
use wayland_protocols::wp::linux_dmabuf::zv1::server::{
    zwp_linux_buffer_params_v1::{self, Error as Fault, ZwpLinuxBufferParamsV1},
    zwp_linux_dmabuf_feedback_v1::{self, TrancheFlags, ZwpLinuxDmabufFeedbackV1},
    zwp_linux_dmabuf_v1::{self, ZwpLinuxDmabufV1},
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
    backend::ClientId, protocol::wl_buffer::WlBuffer,
};

use super::{
    Shell,
    buffer::Buffer,
    surface::SurfaceId,
    tally::{Counted, Counts},
};

const MODIFIERS_SINCE: u32 = 3;
const FEEDBACK_SINCE: u32 = 4;

#[derive(Debug)]
pub struct Drawn {
    pub number: u64,
    pub memory: DmaBuf,
    _counted: Option<Counted>,
}

#[derive(Debug)]
pub struct Advised {
    surface: Option<SurfaceId>,
    raw: ZwpLinuxDmabufFeedbackV1,
    gpu: Arc<Gpu>,
}

#[derive(Debug)]
pub struct Gpu {
    device: u64,
    layouts: Vec<Layout>,
    table: File,
}

impl Gpu {
    const BYTES_OF_AN_ENTRY: usize = 16;

    pub fn new(device: DeviceNumber, layouts: Vec<Layout>) -> io::Result<Self> {
        let layouts: Vec<_> = layouts.into_iter().take(u16::MAX.into()).collect();
        let table = File::from(memfd_create(
            "formats",
            MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
        )?);
        let entries: Vec<u8> = layouts
            .iter()
            .flat_map(|layout| {
                let mut entry = [0; Self::BYTES_OF_AN_ENTRY];

                entry[..4].copy_from_slice(&layout.format.to_ne_bytes());
                entry[8..].copy_from_slice(&layout.modifier.to_ne_bytes());
                entry
            })
            .collect();

        table.write_all_at(&entries, 0)?;
        fcntl_add_seals(
            &table,
            SealFlags::SHRINK | SealFlags::GROW | SealFlags::WRITE | SealFlags::SEAL,
        )?;

        Ok(Self {
            device: makedev(device.major, device.minor),
            layouts,
            table,
        })
    }

    fn tell(&self, feedback: &ZwpLinuxDmabufFeedbackV1, shown_as_they_are: &[(u32, u64)]) {
        let device = self.device.to_ne_bytes().to_vec();
        let places_of = |is_meant: &dyn Fn(&Layout) -> bool| -> Vec<u8> {
            (0_u16..)
                .zip(&self.layouts)
                .filter(|(_, layout)| is_meant(layout))
                .flat_map(|(place, _)| place.to_ne_bytes())
                .collect()
        };
        let direct = places_of(&|layout| {
            shown_as_they_are.contains(&(DmaBuf::opaque(layout.format), layout.modifier))
        });

        feedback.format_table(
            self.table.as_fd(),
            (self.layouts.len() * Self::BYTES_OF_AN_ENTRY) as u32,
        );
        feedback.main_device(device.clone());

        if !direct.is_empty() {
            feedback.tranche_target_device(device.clone());
            feedback.tranche_flags(TrancheFlags::Scanout);
            feedback.tranche_formats(direct);
            feedback.tranche_done();
        }

        feedback.tranche_target_device(device);
        feedback.tranche_flags(TrancheFlags::empty());
        feedback.tranche_formats(places_of(&|_| true));
        feedback.tranche_done();
        feedback.done();
    }
}

#[derive(Debug)]
struct Plane {
    counted: Option<Counted>,
    memory: OwnedFd,
    laid_out: PlaneLayout,
    modifier: u64,
}

#[derive(Debug, Default)]
pub struct Parts {
    planes: BTreeMap<u32, Plane>,
    is_used: bool,
}

pub type Assembled = HashMap<ZwpLinuxBufferParamsV1, Parts>;

impl Parts {
    fn assembled(
        self,
        layouts: &[Layout],
        size: Size,
        format: u32,
    ) -> Result<(DmaBuf, Option<Counted>), (Fault, &'static str)> {
        let count = self.planes.len() as u32;
        let is_whole = count > 0 && self.planes.keys().copied().eq(0..count);
        let mut planes = self.planes.into_values();

        let Some(first) = planes.next().filter(|_| is_whole) else {
            return Err((Fault::Incomplete, "a plane is missing"));
        };

        if size.width <= 0 || size.height <= 0 {
            return Err((Fault::InvalidDimensions, "a picture is not empty"));
        }

        let modifier = first.modifier;
        let is_known = layouts
            .iter()
            .any(|known| (known.format, known.modifier, known.planes) == (format, modifier, count));

        if !is_known {
            return Err((Fault::InvalidFormat, "the format was not offered"));
        }

        let (length, inode) = measured(&first.memory)
            .map_err(|_| (Fault::InvalidWlBuffer, "the memory cannot be measured"))?;
        let rows = u64::from(first.laid_out.stride) * u64::from(size.height.unsigned_abs());
        let mut laid_out = vec![first.laid_out];

        let mut fits = u64::from(first.laid_out.offset) + rows <= length;

        for plane in planes {
            let is_alike = plane.modifier == modifier
                && measured(&plane.memory).is_ok_and(|(_, other)| other == inode);

            if !is_alike {
                return Err((
                    Fault::InvalidWlBuffer,
                    "the planes are not of one memory and one layout",
                ));
            }

            fits &= u64::from(plane.laid_out.offset) + u64::from(plane.laid_out.stride) <= length;
            laid_out.push(plane.laid_out);
        }

        if !fits {
            return Err((Fault::OutOfBounds, "the picture leaves its memory"));
        }

        let whole = DmaBuf {
            memory: first.memory,
            size,
            format,
            modifier,
            planes: laid_out,
        };

        Ok((whole, first.counted))
    }
}

fn measured(memory: &OwnedFd) -> io::Result<(u64, (u64, u64))> {
    let told = fstat(memory)?;
    let length = File::from(memory.try_clone()?).seek(SeekFrom::End(0))?;

    Ok((length, (told.st_dev, told.st_ino)))
}

impl GlobalDispatch<ZwpLinuxDmabufV1, Arc<Gpu>> for Shell {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<ZwpLinuxDmabufV1>,
        gpu: &Arc<Gpu>,
        data: &mut DataInit<'_, Self>,
    ) {
        let raw = data.init(new, Arc::clone(gpu));

        if raw.version() == MODIFIERS_SINCE {
            for layout in &gpu.layouts {
                raw.modifier(
                    layout.format,
                    (layout.modifier >> 32) as u32,
                    layout.modifier as u32,
                );
            }
        } else if raw.version() < FEEDBACK_SINCE {
            let mut formats: Vec<_> = gpu.layouts.iter().map(|layout| layout.format).collect();

            formats.dedup();

            for format in formats {
                raw.format(format);
            }
        }
    }
}

impl Dispatch<ZwpLinuxDmabufV1, Arc<Gpu>> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        _: &ZwpLinuxDmabufV1,
        request: zwp_linux_dmabuf_v1::Request,
        gpu: &Arc<Gpu>,
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwp_linux_dmabuf_v1::Request::CreateParams { params_id } => {
                let params = data.init(params_id, Arc::clone(gpu));

                shell.assembled.insert(params, Parts::default());
            }

            zwp_linux_dmabuf_v1::Request::GetDefaultFeedback { id } => {
                let raw = data.init(id, ());

                gpu.tell(&raw, &[]);
                shell.advised.push(Advised {
                    surface: None,
                    raw,
                    gpu: Arc::clone(gpu),
                });
            }

            zwp_linux_dmabuf_v1::Request::GetSurfaceFeedback { id, surface } => {
                let raw = data.init(id, ());

                let Some(&surface) = surface.data::<SurfaceId>() else {
                    return;
                };
                let screen = shell
                    .filling
                    .iter()
                    .find(|(_, filling)| **filling == surface)
                    .map(|(screen, _)| screen.clone());

                gpu.tell(&raw, shell.shown_as_they_are_on(screen.as_deref()));
                shell.advised.push(Advised {
                    surface: Some(surface),
                    raw,
                    gpu: Arc::clone(gpu),
                });
            }

            _ => {}
        }
    }
}

impl Dispatch<ZwpLinuxDmabufFeedbackV1, ()> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ZwpLinuxDmabufFeedbackV1,
        _: zwp_linux_dmabuf_feedback_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &ZwpLinuxDmabufFeedbackV1, (): &()) {
        shell.advised.retain(|advised| advised.raw != *raw);
    }
}

impl Shell {
    pub fn shows_as_they_are(&mut self, screen: &str, layouts: &[(u32, u64)]) {
        self.shown_as_they_are
            .insert(screen.to_owned(), layouts.to_vec());
    }

    fn shown_as_they_are_on(&self, screen: Option<&str>) -> &[(u32, u64)] {
        screen
            .and_then(|screen| self.shown_as_they_are.get(screen))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub(super) fn is_advised_by(&mut self, gpu: &Arc<Gpu>) {
        for advised in &mut self.advised {
            advised.gpu = Arc::clone(gpu);
        }

        self.advise_all_anew();
    }

    pub fn advise_all_anew(&self) {
        for Advised { surface, raw, gpu } in &self.advised {
            let screen = self
                .filling
                .iter()
                .find(|(_, filling)| Some(**filling) == *surface)
                .and_then(|(screen, _)| self.shown_as_they_are.get(screen));

            gpu.tell(raw, screen.map_or(&[], Vec::as_slice));
        }
    }

    pub(super) fn advise_what_fills(&mut self) {
        let filling: HashMap<String, SurfaceId> = self
            .screens
            .iter()
            .filter_map(|screen| {
                let name = &screen.shown.name;

                Some((name.clone(), self.what_fills(name)?))
            })
            .collect();

        if filling == self.filling {
            return;
        }

        let screen_of = |filling: &HashMap<String, SurfaceId>, surface: Option<SurfaceId>| {
            filling
                .iter()
                .find(|(_, known)| Some(**known) == surface)
                .map(|(screen, _)| screen.clone())
        };

        for Advised { surface, raw, gpu } in &self.advised {
            let screen = screen_of(&filling, *surface);

            if screen != screen_of(&self.filling, *surface) {
                gpu.tell(raw, self.shown_as_they_are_on(screen.as_deref()));
            }
        }

        self.filling = filling;
    }

    fn drawn(
        &mut self,
        raw: &ZwpLinuxBufferParamsV1,
        gpu: &Gpu,
        size: Size,
        format: u32,
        is_plain: bool,
    ) -> Option<Result<Buffer, (Fault, &'static str)>> {
        let parts = self.assembled.get_mut(raw)?;

        if parts.is_used {
            raw.post_error(Fault::AlreadyUsed, "a picture was made of this already");
            return None;
        }

        let parts = std::mem::replace(
            parts,
            Parts {
                is_used: true,
                ..Parts::default()
            },
        );
        let made = if is_plain {
            parts.assembled(&gpu.layouts, size, format)
        } else {
            Err((
                Fault::InvalidWlBuffer,
                "a picture is neither turned nor interlaced",
            ))
        };

        Some(made.map(|(memory, counted)| {
            Buffer::Drawn(Arc::new(Drawn {
                number: self.next_number(),
                memory,
                _counted: counted,
            }))
        }))
    }
}

impl Dispatch<ZwpLinuxBufferParamsV1, Arc<Gpu>> for Shell {
    fn request(
        shell: &mut Self,
        client: &Client,
        raw: &ZwpLinuxBufferParamsV1,
        request: zwp_linux_buffer_params_v1::Request,
        gpu: &Arc<Gpu>,
        handle: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        const MOST_PLANES: u32 = 4;

        match request {
            zwp_linux_buffer_params_v1::Request::Add {
                fd,
                plane_idx,
                offset,
                stride,
                modifier_hi,
                modifier_lo,
            } => {
                let counted = shell.count(raw, Counts::Files);
                let Some(parts) = shell.assembled.get_mut(raw) else {
                    return;
                };
                let plane = Plane {
                    counted,
                    memory: fd,
                    laid_out: PlaneLayout { offset, stride },
                    modifier: u64::from(modifier_hi) << 32 | u64::from(modifier_lo),
                };

                if parts.is_used {
                    raw.post_error(Fault::AlreadyUsed, "a picture was made of this already");
                } else if plane_idx >= MOST_PLANES {
                    raw.post_error(Fault::PlaneIdx, "a picture has no more than four planes");
                } else if parts.planes.insert(plane_idx, plane).is_some() {
                    raw.post_error(Fault::PlaneSet, "the plane is there already");
                }
            }

            zwp_linux_buffer_params_v1::Request::Create {
                width,
                height,
                format,
                flags,
            } => {
                let is_plain = flags.into_result().is_ok_and(|flags| flags.is_empty());
                let size = Size { width, height };

                match shell.drawn(raw, gpu, size, format, is_plain) {
                    None => {}

                    Some(Ok(buffer)) => {
                        let made =
                            client.create_resource::<WlBuffer, _, Self>(handle, 1, Some(buffer));

                        if let Ok(made) = made {
                            raw.created(&made);
                        }
                    }

                    Some(Err((
                        fault @ (Fault::Incomplete | Fault::InvalidDimensions | Fault::OutOfBounds),
                        why,
                    ))) => raw.post_error(fault, why),
                    Some(Err(_)) => raw.failed(),
                }
            }

            zwp_linux_buffer_params_v1::Request::CreateImmed {
                buffer_id,
                width,
                height,
                format,
                flags,
            } => {
                let is_plain = matches!(flags, WEnum::Value(flags) if flags.is_empty());
                let made = shell.drawn(raw, gpu, Size { width, height }, format, is_plain);

                if let Some(Err((fault, why))) = made {
                    raw.post_error(fault, why);
                }

                data.init(buffer_id, made.and_then(Result::ok));
            }

            _ => {}
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &ZwpLinuxBufferParamsV1, _: &Arc<Gpu>) {
        shell.assembled.remove(raw);
    }
}
