use std::{
    fs::File,
    io,
    os::{
        fd::{AsFd, BorrowedFd, OwnedFd},
        unix::fs::FileExt,
    },
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use parking_lot::Mutex;
use rustix::{
    event::{EventfdFlags, eventfd},
    fs::{FileType, OFlags, SeekFrom, fcntl_getfl, fstat, seek},
    io::{read, write},
};
use vde_color::{
    Chromaticity, Described, Nits, Primaries, Signal,
    icc::{Error as IccError, Profile, ReadError},
};
use wayland_protocols::wp::color_management::v1::server::{
    wp_color_management_output_v1::{self, WpColorManagementOutputV1},
    wp_color_management_surface_feedback_v1::{self, WpColorManagementSurfaceFeedbackV1},
    wp_color_management_surface_v1::{self, WpColorManagementSurfaceV1},
    wp_color_manager_v1::{
        self, Feature, Primaries as Named, RenderIntent, TransferFunction, WpColorManagerV1,
    },
    wp_image_description_creator_icc_v1::{self, WpImageDescriptionCreatorIccV1},
    wp_image_description_creator_params_v1::{self, WpImageDescriptionCreatorParamsV1},
    wp_image_description_info_v1::{self, WpImageDescriptionInfoV1},
    wp_image_description_v1::{self, Cause, WpImageDescriptionV1},
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, backend::ClientId,
};

use super::{Shell, offering::Audience, screens::DONE_SINCE, surface::SurfaceId};

const CLEAR_SRGB_SINCE: u32 = 2;
const LONG_NUMBERS_SINCE: u32 = 2;
const WINDOWS_BT2100_SINCE: u32 = 3;
const MILLIONTHS: f64 = 1e6;
const TEN_THOUSANDTHS: f64 = 1e4;
const MOST_ICC_BYTES: u32 = 32 * 1024 * 1024;
const MOST_PROFILES_IN_FLIGHT: usize = 8;
const INTENTS: [RenderIntent; 2] = [RenderIntent::Perceptual, RenderIntent::Relative];
const NAMED: [(Named, Primaries); 7] = [
    (Named::Srgb, Primaries::BT709),
    (Named::Pal, Primaries::PAL),
    (Named::Ntsc, Primaries::NTSC),
    (Named::Bt2020, Primaries::BT2020),
    (Named::DciP3, Primaries::DCI_P3),
    (Named::DisplayP3, Primaries::DISPLAY_P3),
    (Named::AdobeRgb, Primaries::ADOBE_RGB),
];

#[derive(Debug)]
pub struct Preferring {
    raw: WpColorManagementSurfaceFeedbackV1,
    surface: SurfaceId,
    told: Option<u64>,
}

#[derive(Debug)]
pub struct Ready {
    described: Mutex<Option<Described>>,
    is_told: bool,
}

#[derive(Debug, Default)]
pub struct IccSource {
    file: Option<IccFile>,
}

#[derive(Debug)]
struct IccFile {
    file: File,
    offset: u64,
    length: u64,
}

enum ProfileFailure {
    OperatingSystem(io::Error),
    Unsupported(IccError),
}

struct ReadProfile {
    job: u64,
    outcome: Result<Described, ProfileFailure>,
}

struct InFlight(Arc<AtomicUsize>);

impl Drop for InFlight {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

pub(super) struct ProfileReader {
    wake: Arc<OwnedFd>,
    completed: Arc<Mutex<Vec<ReadProfile>>>,
    pending: Vec<(u64, WpImageDescriptionV1)>,
    in_flight: Arc<AtomicUsize>,
    next_job: u64,
}

impl ProfileReader {
    fn new() -> io::Result<Self> {
        let wake = eventfd(0, EventfdFlags::NONBLOCK | EventfdFlags::CLOEXEC)?;

        Ok(Self {
            wake: Arc::new(wake),
            completed: Arc::new(Mutex::new(Vec::new())),
            pending: Vec::new(),
            in_flight: Arc::new(AtomicUsize::new(0)),
            next_job: 0,
        })
    }
}

#[derive(Debug, Default)]
pub struct Said {
    curve: Option<(Signal, Nits)>,
    primaries: Option<Primaries>,
    nits: Option<Nits>,
    mastered_in: Option<Primaries>,
    mastered_at: Option<(f64, f64)>,
    brightest: Option<f64>,
    brightest_on_average: Option<f64>,
}

impl Said {
    fn is_whole(&self) -> bool {
        self.curve.is_some() && self.primaries.is_some()
    }

    fn is_sound(&self, is_first_version: bool) -> bool {
        let is_ordered = self
            .brightest_on_average
            .zip(self.brightest)
            .is_none_or(|(average, most)| average <= most);
        let is_mastered = |light: f64| {
            self.mastered_at
                .is_none_or(|(least, most)| light > least && light <= most)
        };

        is_ordered
            && (!is_first_version
                || [self.brightest, self.brightest_on_average]
                    .into_iter()
                    .flatten()
                    .all(is_mastered))
    }

    fn described(&self) -> Option<Described> {
        let (signal, usual) = self.curve?;
        let primaries = self
            .primaries
            .filter(Primaries::are_plausible)
            .filter(|_| self.mastered_in.is_none_or(|within| within.are_plausible()))?;
        let mastered = self.mastered_at.map(|(_, most)| most);
        let brightest = [mastered, self.brightest]
            .into_iter()
            .flatten()
            .reduce(f64::min);

        Some(Described {
            primaries,
            signal,
            nits: self.nits.unwrap_or(usual),
            brightest,
            target: self.mastered_in,
        })
    }
}

impl Shell {
    pub fn shows_colours(&mut self, screen: &str, colours: Described) {
        let number = self.next_number();
        let Some(screen) = self
            .screens
            .iter_mut()
            .find(|known| known.shown.name == screen)
        else {
            return;
        };

        if screen.colours.1 == colours {
            return;
        }

        screen.colours = (number, colours);

        for told in &self.coloured_screens {
            if told.data() == Some(&screen.shown.name) {
                told.image_description_changed();

                for output in &screen.bound {
                    if output.id().same_client_as(&told.id()) && output.version() >= DONE_SINCE {
                        output.done();
                    }
                }
            }
        }

        self.tell_the_preferred_colours();
        self.tell_the_captures();
    }

    pub fn profiles_ready(&self) -> Option<BorrowedFd<'_>> {
        self.profile_reader
            .as_ref()
            .filter(|reader| !reader.pending.is_empty())
            .map(|reader| reader.wake.as_fd())
    }

    pub fn answers_what_was_asked_of_colours(&mut self) {
        self.deliver_read_profiles();

        for (information, described) in self.asked_of_colours.drain(..) {
            tell_all(&information, &described);
        }
    }

    fn deliver_read_profiles(&mut self) {
        let ready: Vec<(WpImageDescriptionV1, Result<Described, ProfileFailure>)> = {
            let Some(reader) = &mut self.profile_reader else {
                return;
            };
            let mut drained = [0u8; 8];

            let _ = read(&*reader.wake, &mut drained);

            let done: Vec<ReadProfile> = reader.completed.lock().drain(..).collect();

            done.into_iter()
                .filter_map(|ReadProfile { job, outcome }| {
                    let at = reader.pending.iter().position(|(known, _)| *known == job)?;
                    let (_, made) = reader.pending.swap_remove(at);

                    made.is_alive().then_some((made, outcome))
                })
                .collect()
        };

        for (made, outcome) in ready {
            match outcome {
                Ok(described) => {
                    if let Some(slot) = made.data::<Ready>() {
                        *slot.described.lock() = Some(described);
                    }

                    let number = self.next_number();

                    if made.version() >= LONG_NUMBERS_SINCE {
                        made.ready2((number >> 32) as u32, number as u32);
                    } else {
                        made.ready(number as u32);
                    }
                }

                Err(ProfileFailure::OperatingSystem(error)) => {
                    made.failed(Cause::OperatingSystem, error.to_string());
                }

                Err(ProfileFailure::Unsupported(error)) => {
                    made.failed(Cause::Unsupported, error.to_string());
                }
            }
        }
    }

    fn read_profile(&mut self, made: WpImageDescriptionV1, file: IccFile) {
        let reader = match &mut self.profile_reader {
            Some(reader) => reader,
            None => match ProfileReader::new() {
                Ok(reader) => self.profile_reader.insert(reader),

                Err(error) => {
                    made.failed(Cause::OperatingSystem, error.to_string());
                    return;
                }
            },
        };

        if reader
            .in_flight
            .try_update(Ordering::AcqRel, Ordering::Acquire, |now| {
                (now < MOST_PROFILES_IN_FLIGHT).then_some(now + 1)
            })
            .is_err()
        {
            made.failed(
                Cause::OperatingSystem,
                "too many profiles are being read".to_owned(),
            );
            return;
        }

        let job = reader.next_job;

        reader.next_job += 1;

        let wake = Arc::clone(&reader.wake);
        let completed = Arc::clone(&reader.completed);
        let guard = InFlight(Arc::clone(&reader.in_flight));

        let spawned = thread::Builder::new()
            .name("icc profile".to_owned())
            .spawn(move || {
                let _guard = guard;
                let outcome = read_icc_file(&file);

                completed.lock().push(ReadProfile { job, outcome });

                let _ = write(&*wake, &1u64.to_ne_bytes());
            });

        match spawned {
            Ok(_) => reader.pending.push((job, made)),

            Err(error) => {
                made.failed(Cause::OperatingSystem, error.to_string());
            }
        }
    }

    pub(super) fn tell_the_preferred_colours(&mut self) {
        let mut preferring = std::mem::take(&mut self.preferring);

        for told in &mut preferring {
            let (number, _) = self.preferred_by(told.surface);

            if told
                .told
                .replace(number)
                .is_some_and(|before| before == number)
            {
                continue;
            }

            if told.raw.version() >= LONG_NUMBERS_SINCE {
                told.raw
                    .preferred_changed2((number >> 32) as u32, number as u32);
            } else {
                told.raw.preferred_changed(number as u32);
            }
        }

        self.preferring = preferring;
    }

    fn preferred_by(&self, surface: SurfaceId) -> (u64, Described) {
        const UNTOLD: u64 = u64::MAX;

        self.surfaces
            .get(&surface)
            .and_then(|surface| surface.on.first())
            .and_then(|on| self.screens.iter().find(|known| known.shown.name == *on))
            .or(self.screens.first())
            .map_or((UNTOLD, Described::SRGB), |screen| screen.colours)
    }

    fn describes(
        &mut self,
        raw: New<WpImageDescriptionV1>,
        (number, described): (Option<u64>, Option<Described>),
        is_told: bool,
        data: &mut DataInit<'_, Self>,
    ) -> WpImageDescriptionV1 {
        let is_ready = described.is_some();
        let made = data.init(
            raw,
            Ready {
                described: Mutex::new(described),
                is_told,
            },
        );

        if is_ready {
            let number = number.unwrap_or_else(|| self.next_number());

            if made.version() >= LONG_NUMBERS_SINCE {
                made.ready2((number >> 32) as u32, number as u32);
            } else {
                made.ready(number as u32);
            }
        }

        made
    }
}

impl GlobalDispatch<WpColorManagerV1, Audience> for Shell {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WpColorManagerV1>,
        _: &Audience,
        data: &mut DataInit<'_, Self>,
    ) {
        const FEATURES: [Feature; 8] = [
            Feature::IccV2V4,
            Feature::Parametric,
            Feature::SetPrimaries,
            Feature::SetTfPower,
            Feature::SetLuminances,
            Feature::SetMasteringDisplayPrimaries,
            Feature::ExtendedTargetVolume,
            Feature::WindowsScrgb,
        ];

        let raw = data.init(new, ());
        let version = raw.version();

        for intent in INTENTS {
            raw.supported_intent(intent);
        }

        for feature in FEATURES {
            raw.supported_feature(feature);
        }

        if version >= WINDOWS_BT2100_SINCE {
            raw.supported_feature(Feature::WindowsBt2100);
        }

        for (function, _) in curves(version) {
            raw.supported_tf_named(function);
        }

        for (named, _) in NAMED {
            raw.supported_primaries_named(named);
        }

        raw.done();
    }

    fn can_view(client: Client, audience: &Audience) -> bool {
        audience.holds(&client)
    }
}

impl Dispatch<WpColorManagerV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &WpColorManagerV1,
        request: wp_color_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        const NITS_OF_A_WINDOWS_WHITE: f64 = 203.0;

        match request {
            wp_color_manager_v1::Request::GetOutput { id, output } => {
                let screen = output.data::<String>().cloned().unwrap_or_default();

                shell.coloured_screens.push(data.init(id, screen));
            }

            wp_color_manager_v1::Request::GetSurface { id, surface } => {
                let Some(&known) = surface.data::<SurfaceId>() else {
                    return;
                };
                let made = data.init(id, known);

                if let Some(surface) = shell.surfaces.get_mut(&known) {
                    if surface.coloured.is_some() {
                        raw.post_error(
                            wp_color_manager_v1::Error::SurfaceExists,
                            "the surface has one already",
                        );
                    } else {
                        surface.coloured = Some(made);
                    }
                }
            }

            wp_color_manager_v1::Request::GetSurfaceFeedback { id, surface } => {
                let Some(&known) = surface.data::<SurfaceId>() else {
                    return;
                };
                let raw = data.init(id, known);

                shell.preferring.push(Preferring {
                    raw,
                    surface: known,
                    told: Some(shell.preferred_by(known).0),
                });
            }

            wp_color_manager_v1::Request::CreateParametricCreator { obj } => {
                data.init(obj, Mutex::default());
            }

            wp_color_manager_v1::Request::CreateIccCreator { obj } => {
                data.init(obj, Mutex::new(IccSource::default()));
            }

            wp_color_manager_v1::Request::CreateWindowsScrgb { image_description } => {
                let described = Described {
                    primaries: Primaries::BT709,
                    signal: Signal::Linear,
                    nits: Nits {
                        white: NITS_OF_A_WINDOWS_WHITE,
                        ..Signal::Linear.usual_nits()
                    },
                    brightest: Some(1000.0),
                    target: None,
                };

                shell.describes(image_description, (None, Some(described)), false, data);
            }

            wp_color_manager_v1::Request::CreateWindowsBt2100 { image_description } => {
                let described = Described {
                    primaries: Primaries::BT2020,
                    signal: Signal::Pq,
                    nits: Signal::Pq.usual_nits(),
                    brightest: None,
                    target: None,
                };

                shell.describes(image_description, (None, Some(described)), false, data);
            }

            wp_color_manager_v1::Request::GetImageDescription {
                image_description, ..
            } => {
                shell
                    .describes(image_description, (None, None), false, data)
                    .failed(Cause::Unsupported, "no such reference was given".to_owned());
            }

            _ => {}
        }
    }
}

impl Dispatch<WpColorManagementOutputV1, String> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        _: &WpColorManagementOutputV1,
        request: wp_color_management_output_v1::Request,
        screen: &String,
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let wp_color_management_output_v1::Request::GetImageDescription { image_description } =
            request
        else {
            return;
        };
        let known = shell
            .screens
            .iter()
            .find(|known| known.shown.name == *screen)
            .map(|known| known.colours);
        let told = (
            known.map(|(number, _)| number),
            known.map(|(_, colours)| colours),
        );

        let made = shell.describes(image_description, told, true, data);

        if known.is_none() {
            made.failed(Cause::NoOutput, "the screen is gone".to_owned());
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &WpColorManagementOutputV1, _: &String) {
        shell.coloured_screens.retain(|known| known != raw);
    }
}

impl Dispatch<WpColorManagementSurfaceV1, SurfaceId> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &WpColorManagementSurfaceV1,
        request: wp_color_management_surface_v1::Request,
        id: &SurfaceId,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, wp_color_management_surface_v1::Request::Destroy) {
            return;
        }

        let Some(surface) = shell.surfaces.get_mut(id) else {
            raw.post_error(
                wp_color_management_surface_v1::Error::Inert,
                "the surface is gone",
            );
            return;
        };

        match request {
            wp_color_management_surface_v1::Request::SetImageDescription {
                image_description,
                render_intent,
            } => {
                let described = image_description
                    .data::<Ready>()
                    .and_then(|ready| *ready.described.lock());
                let is_known = render_intent
                    .into_result()
                    .is_ok_and(|intent| INTENTS.contains(&intent));

                if !is_known {
                    raw.post_error(
                        wp_color_management_surface_v1::Error::RenderIntent,
                        "colours are not brought over like that",
                    );
                } else if described.is_none() {
                    raw.post_error(
                        wp_color_management_surface_v1::Error::ImageDescription,
                        "the description is not ready",
                    );
                } else {
                    surface.pending.colours = described;
                }
            }

            wp_color_management_surface_v1::Request::UnsetImageDescription => {
                surface.pending.colours = Some(Described::SRGB);
            }

            _ => {}
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &WpColorManagementSurfaceV1, id: &SurfaceId) {
        if let Some(surface) = shell.surfaces.get_mut(id)
            && surface.coloured.take_if(|known| known == raw).is_some()
        {
            surface.pending.colours = Some(Described::SRGB);
        }
    }
}

impl Dispatch<WpColorManagementSurfaceFeedbackV1, SurfaceId> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &WpColorManagementSurfaceFeedbackV1,
        request: wp_color_management_surface_feedback_v1::Request,
        id: &SurfaceId,
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let (wp_color_management_surface_feedback_v1::Request::GetPreferred { image_description }
        | wp_color_management_surface_feedback_v1::Request::GetPreferredParametric {
            image_description,
        }) = request
        else {
            return;
        };
        let (number, colours) = shell.preferred_by(*id);

        shell.describes(image_description, (Some(number), Some(colours)), true, data);

        if !shell.surfaces.contains_key(id) {
            raw.post_error(
                wp_color_management_surface_feedback_v1::Error::Inert,
                "the surface is gone",
            );
        }
    }

    fn destroyed(
        shell: &mut Self,
        _: ClientId,
        raw: &WpColorManagementSurfaceFeedbackV1,
        _: &SurfaceId,
    ) {
        shell.preferring.retain(|known| known.raw != *raw);
    }
}

impl Dispatch<WpImageDescriptionCreatorIccV1, Mutex<IccSource>> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &WpImageDescriptionCreatorIccV1,
        request: wp_image_description_creator_icc_v1::Request,
        source: &Mutex<IccSource>,
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        use wp_image_description_creator_icc_v1::{Error, Request};

        let mut source = source.lock();

        match request {
            Request::SetIccFile {
                icc_profile,
                offset,
                length,
            } => {
                if source.file.is_some() {
                    raw.post_error(Error::AlreadySet, "a profile was given already");
                    return;
                }

                if length == 0 || length > MOST_ICC_BYTES {
                    raw.post_error(Error::BadSize, "the profile is empty or too large");
                    return;
                }

                let Ok(flags) = fcntl_getfl(&icc_profile) else {
                    raw.post_error(Error::BadFd, "the profile file cannot be checked");
                    return;
                };
                let mode = flags & OFlags::ACCMODE;

                if mode == OFlags::WRONLY || flags.contains(OFlags::PATH) {
                    raw.post_error(Error::BadFd, "the profile file cannot be read");
                    return;
                }

                let Ok(meta) = fstat(&icc_profile) else {
                    raw.post_error(Error::BadFd, "the profile file cannot be checked");
                    return;
                };

                if FileType::from_raw_mode(meta.st_mode) != FileType::RegularFile
                    || seek(&icc_profile, SeekFrom::Current(0)).is_err()
                {
                    raw.post_error(Error::BadFd, "the profile file is not seekable");
                    return;
                }

                let end = u64::from(offset) + u64::from(length);
                let size = u64::try_from(meta.st_size).unwrap_or(0);

                if end > size {
                    raw.post_error(
                        Error::OutOfFile,
                        "the profile runs past the end of the file",
                    );
                    return;
                }

                source.file = Some(IccFile {
                    file: File::from(icc_profile),
                    offset: u64::from(offset),
                    length: u64::from(length),
                });
            }

            Request::Create { image_description } => {
                let Some(file) = source.file.take() else {
                    shell.describes(image_description, (None, None), false, data);
                    raw.post_error(Error::IncompleteSet, "no profile file was given");
                    return;
                };
                let made = shell.describes(image_description, (None, None), false, data);

                shell.read_profile(made, file);
            }

            _ => {}
        }
    }
}

impl Dispatch<WpImageDescriptionCreatorParamsV1, Mutex<Said>> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &WpImageDescriptionCreatorParamsV1,
        request: wp_image_description_creator_params_v1::Request,
        said: &Mutex<Said>,
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        use wp_image_description_creator_params_v1::{Error, Request};

        const GENTLEST: f64 = 1.0;
        const STEEPEST: f64 = 10.0;

        let mut said = said.lock();

        let is_first = match request {
            Request::Create { image_description } => {
                let described = said.described().filter(|_| said.is_whole());
                let is_sound = said.is_sound(raw.version() < LONG_NUMBERS_SINCE);
                let made = shell.describes(image_description, (None, described), false, data);

                if !said.is_whole() {
                    raw.post_error(Error::IncompleteSet, "a curve or the corners are missing");
                } else if !is_sound {
                    raw.post_error(Error::InvalidLuminance, "the brightest light is not that");
                } else if described.is_none() {
                    made.failed(
                        Cause::Unsupported,
                        "no screen has corners like these".to_owned(),
                    );
                }

                return;
            }

            Request::SetTfNamed { tf } => {
                let found = tf.into_result().ok().and_then(|wanted| {
                    curves(raw.version())
                        .find(|(function, _)| *function == wanted)
                        .map(|(_, curve)| curve)
                });
                let Some(curve) = found else {
                    raw.post_error(Error::InvalidTf, "the curve was not offered");
                    return;
                };

                said.curve.replace(curve).is_none()
            }

            Request::SetTfPower { eexp } => {
                let gamma = f64::from(eexp) / TEN_THOUSANDTHS;

                if !(GENTLEST..=STEEPEST).contains(&gamma) {
                    raw.post_error(Error::InvalidTf, "the curve is too flat or too steep");
                    return;
                }

                let signal = Signal::Gamma(gamma);

                said.curve.replace((signal, signal.usual_nits())).is_none()
            }

            Request::SetPrimariesNamed { primaries } => {
                let found = primaries
                    .into_result()
                    .ok()
                    .and_then(|wanted| NAMED.into_iter().find(|(named, _)| *named == wanted));
                let Some((_, primaries)) = found else {
                    raw.post_error(
                        Error::InvalidPrimariesNamed,
                        "the corners were not offered by that name",
                    );
                    return;
                };

                said.primaries.replace(primaries).is_none()
            }

            Request::SetPrimaries {
                r_x,
                r_y,
                g_x,
                g_y,
                b_x,
                b_y,
                w_x,
                w_y,
            } => said
                .primaries
                .replace(corners([(r_x, r_y), (g_x, g_y), (b_x, b_y), (w_x, w_y)]))
                .is_none(),

            Request::SetLuminances {
                min_lum,
                max_lum,
                reference_lum,
            } => {
                let least = f64::from(min_lum) / TEN_THOUSANDTHS;
                let nits = Nits {
                    least,
                    most: f64::from(max_lum),
                    white: f64::from(reference_lum),
                };

                if nits.most <= least || nits.white <= least {
                    raw.post_error(Error::InvalidLuminance, "nothing is darker than black");
                    return;
                }

                said.nits.replace(nits).is_none()
            }

            Request::SetMasteringDisplayPrimaries {
                r_x,
                r_y,
                g_x,
                g_y,
                b_x,
                b_y,
                w_x,
                w_y,
            } => said
                .mastered_in
                .replace(corners([(r_x, r_y), (g_x, g_y), (b_x, b_y), (w_x, w_y)]))
                .is_none(),

            Request::SetMasteringLuminance { min_lum, max_lum } => {
                let light = (f64::from(min_lum) / TEN_THOUSANDTHS, f64::from(max_lum));

                if light.1 <= light.0 {
                    raw.post_error(Error::InvalidLuminance, "nothing is darker than black");
                    return;
                }

                said.mastered_at.replace(light).is_none()
            }

            Request::SetMaxCll { max_cll } => said.brightest.replace(f64::from(max_cll)).is_none(),

            Request::SetMaxFall { max_fall } => said
                .brightest_on_average
                .replace(f64::from(max_fall))
                .is_none(),

            _ => return,
        };

        if !is_first {
            raw.post_error(Error::AlreadySet, "that was said already");
        }
    }
}

impl Dispatch<WpImageDescriptionV1, Ready> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &WpImageDescriptionV1,
        request: wp_image_description_v1::Request,
        ready: &Ready,
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let wp_image_description_v1::Request::GetInformation { information } = request else {
            return;
        };
        let information = data.init(information, ());

        let described = *ready.described.lock();

        match described {
            None => raw.post_error(
                wp_image_description_v1::Error::NotReady,
                "the description is not ready",
            ),

            Some(_) if !ready.is_told => raw.post_error(
                wp_image_description_v1::Error::NoInformation,
                "a program knows what it said itself",
            ),

            Some(described) => shell.asked_of_colours.push((information, described)),
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &WpImageDescriptionV1, _: &Ready) {
        if let Some(reader) = &mut shell.profile_reader {
            reader.pending.retain(|(_, known)| known != raw);
        }
    }
}

impl Dispatch<WpImageDescriptionInfoV1, ()> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WpImageDescriptionInfoV1,
        _: wp_image_description_info_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

fn read_icc_file(icc: &IccFile) -> Result<Described, ProfileFailure> {
    let profile = Profile::read_from(icc.length, |at, into| {
        let place = icc
            .offset
            .checked_add(at)
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;

        icc.file.read_exact_at(into, place)
    })
    .map_err(|error| match error {
        ReadError::Io(source) => ProfileFailure::OperatingSystem(source),
        ReadError::Profile(source) => ProfileFailure::Unsupported(source),
    })?;

    profile.described().map_err(ProfileFailure::Unsupported)
}

fn curves(version: u32) -> impl Iterator<Item = (TransferFunction, (Signal, Nits))> {
    const NITS_OF_A_STUDIO: Nits = Nits {
        least: 0.01,
        most: 100.0,
        white: 100.0,
    };

    let by_version: &[(TransferFunction, Signal)] = if version >= CLEAR_SRGB_SINCE {
        &[(TransferFunction::CompoundPower24, Signal::Srgb)]
    } else {
        &[
            (TransferFunction::Srgb, Signal::Srgb),
            (TransferFunction::ExtSrgb, Signal::Srgb),
        ]
    };

    [
        (TransferFunction::Gamma22, Signal::Gamma(2.2)),
        (TransferFunction::Gamma28, Signal::Gamma(2.8)),
        (TransferFunction::ExtLinear, Signal::Linear),
        (TransferFunction::St2084Pq, Signal::Pq),
        (TransferFunction::Hlg, Signal::Hlg),
    ]
    .into_iter()
    .chain(by_version.iter().copied())
    .map(|(function, signal)| (function, (signal, signal.usual_nits())))
    .chain([(
        TransferFunction::Bt1886,
        (Signal::Gamma(2.4), NITS_OF_A_STUDIO),
    )])
}

fn corners(told: [(i32, i32); 4]) -> Primaries {
    let [red, green, blue, white] = told.map(|(x, y)| Chromaticity {
        x: f64::from(x) / MILLIONTHS,
        y: f64::from(y) / MILLIONTHS,
    });

    Primaries {
        red,
        green,
        blue,
        white,
    }
}

fn tell_all(information: &WpImageDescriptionInfoV1, described: &Described) {
    let whole = |value: f64| (value * MILLIONTHS).round() as i32;
    let flat = |primaries: &Primaries| {
        [
            primaries.red,
            primaries.green,
            primaries.blue,
            primaries.white,
        ]
        .map(|corner| (whole(corner.x), whole(corner.y)))
    };
    let Nits { least, most, white } = described.nits;
    let least = (least * TEN_THOUSANDTHS).round() as u32;
    let named = NAMED
        .into_iter()
        .find(|(_, primaries)| *primaries == described.primaries);
    let curve = match described.signal {
        Signal::Gamma(gamma) => {
            information.tf_power((gamma * TEN_THOUSANDTHS).round() as u32);

            (gamma == 2.2).then_some(TransferFunction::Gamma22)
        }

        Signal::Srgb if information.version() < CLEAR_SRGB_SINCE => Some(TransferFunction::Srgb),
        Signal::Srgb => Some(TransferFunction::CompoundPower24),
        Signal::Linear => Some(TransferFunction::ExtLinear),
        Signal::Pq => Some(TransferFunction::St2084Pq),
        Signal::Hlg => Some(TransferFunction::Hlg),
        Signal::Parametric(_) | Signal::Table(_) => None,
    };

    let [(r_x, r_y), (g_x, g_y), (b_x, b_y), (w_x, w_y)] = flat(&described.primaries);

    information.primaries(r_x, r_y, g_x, g_y, b_x, b_y, w_x, w_y);

    if let Some((named, _)) = named {
        information.primaries_named(named);
    }

    if let Some(curve) = curve {
        information.tf_named(curve);
    }

    information.luminances(least, most.round() as u32, white.round() as u32);

    let [(r_x, r_y), (g_x, g_y), (b_x, b_y), (w_x, w_y)] =
        flat(&described.target.unwrap_or(described.primaries));

    information.target_primaries(r_x, r_y, g_x, g_y, b_x, b_y, w_x, w_y);
    information.target_luminance(least, described.brightest.unwrap_or(most).round() as u32);
    information.done();
}
