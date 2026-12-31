use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, Write},
    os::{
        fd::{AsFd, AsRawFd},
        unix::fs::MetadataExt,
    },
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use parking_lot::{Condvar, Mutex};
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{MemfdFlags, Mode, OFlags, fstat, memfd_create, open},
    pipe::pipe,
};
use vde_color::{Described, Display as Panel, Nits, Primaries, Signal, Transfer};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum, backend::ObjectId, delegate_noop,
};
use wayland_protocols::wp::color_management::v1::client::{
    wp_color_management_output_v1::{self, WpColorManagementOutputV1},
    wp_color_management_surface_feedback_v1::{self, WpColorManagementSurfaceFeedbackV1},
    wp_color_management_surface_v1::WpColorManagementSurfaceV1,
    wp_color_manager_v1::{
        self, Feature, Primaries as Named, RenderIntent, TransferFunction, WpColorManagerV1,
    },
    wp_image_description_creator_icc_v1::WpImageDescriptionCreatorIccV1,
    wp_image_description_creator_params_v1::WpImageDescriptionCreatorParamsV1,
    wp_image_description_info_v1::{self, WpImageDescriptionInfoV1},
    wp_image_description_v1::{self, Cause, WpImageDescriptionV1},
};

use super::{Desk, Heard, Program};
use crate::shell::profiles::{
    MOST_PROFILES_WAITING_OF_A_CLIENT, MOST_THREADS_READING, Starts, read_icc_file, start_a_thread,
};

#[derive(Debug, Default, PartialEq)]
pub struct Coloured {
    features: Vec<Feature>,
    curves: Vec<TransferFunction>,
    ready: Vec<u64>,
    answered: Vec<ObjectId>,
    failed: usize,
    refused: Vec<ObjectId>,
    causes: Vec<Cause>,
    changed: usize,
    preferred: Vec<u64>,
    named: Vec<Named>,
    curved: Vec<TransferFunction>,
    luminances: Vec<(u32, u32, u32)>,
    target: Vec<(i32, i32)>,
    brightest: Vec<u32>,
    done: usize,
}

const fn long(high: u32, low: u32) -> u64 {
    (high as u64) << 32 | low as u64
}

macro_rules! heard {
    ($interface:ty, $event:path, $heard:ident, $body:expr) => {
        impl Dispatch<$interface, ()> for Heard {
            fn event(
                $heard: &mut Self,
                _: &$interface,
                event: $event,
                (): &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                $body(&mut $heard.coloured, event);
            }
        }
    };
}

heard!(
    WpColorManagerV1,
    wp_color_manager_v1::Event,
    heard,
    |coloured: &mut Coloured, event| match event {
        wp_color_manager_v1::Event::SupportedFeature {
            feature: WEnum::Value(feature),
        } => coloured.features.push(feature),
        wp_color_manager_v1::Event::SupportedTfNamed {
            tf: WEnum::Value(curve),
        } => coloured.curves.push(curve),
        _ => {}
    }
);
impl Dispatch<WpImageDescriptionV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        described: &WpImageDescriptionV1,
        event: wp_image_description_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let coloured = &mut heard.coloured;

        match event {
            wp_image_description_v1::Event::Ready2 {
                identity_hi,
                identity_lo,
            } => {
                coloured.ready.push(long(identity_hi, identity_lo));
                coloured.answered.push(described.id());
            }

            wp_image_description_v1::Event::Failed { cause, .. } => {
                coloured.failed += 1;
                coloured.refused.push(described.id());

                if let WEnum::Value(cause) = cause {
                    coloured.causes.push(cause);
                }
            }

            _ => {}
        }
    }
}
heard!(
    WpColorManagementOutputV1,
    wp_color_management_output_v1::Event,
    heard,
    |coloured: &mut Coloured, _| coloured.changed += 1
);
heard!(
    WpColorManagementSurfaceFeedbackV1,
    wp_color_management_surface_feedback_v1::Event,
    heard,
    |coloured: &mut Coloured, event| {
        if let wp_color_management_surface_feedback_v1::Event::PreferredChanged2 {
            identity_hi,
            identity_lo,
        } = event
        {
            coloured.preferred.push(long(identity_hi, identity_lo));
        }
    }
);
heard!(
    WpImageDescriptionInfoV1,
    wp_image_description_info_v1::Event,
    heard,
    |coloured: &mut Coloured, event| match event {
        wp_image_description_info_v1::Event::PrimariesNamed {
            primaries: WEnum::Value(named),
        } => coloured.named.push(named),
        wp_image_description_info_v1::Event::TfNamed {
            tf: WEnum::Value(curve),
        } => coloured.curved.push(curve),
        wp_image_description_info_v1::Event::Luminances {
            min_lum,
            max_lum,
            reference_lum,
        } => coloured.luminances.push((min_lum, max_lum, reference_lum)),
        wp_image_description_info_v1::Event::TargetPrimaries { r_x, r_y, .. } => {
            coloured.target.push((r_x, r_y));
        }
        wp_image_description_info_v1::Event::TargetLuminance { max_lum, .. } => {
            coloured.brightest.push(max_lum);
        }
        wp_image_description_info_v1::Event::Done => coloured.done += 1,
        _ => {}
    }
);

delegate_noop!(Heard: WpColorManagementSurfaceV1);
delegate_noop!(Heard: WpImageDescriptionCreatorIccV1);
delegate_noop!(Heard: WpImageDescriptionCreatorParamsV1);

fn film(program: &Program) -> WpImageDescriptionV1 {
    let creator = program
        .global::<WpColorManagerV1>()
        .create_parametric_creator(&program.handle, ());

    creator.set_tf_named(TransferFunction::St2084Pq);
    creator.set_primaries_named(Named::Bt2020);
    creator.set_mastering_luminance(50, 4000);
    creator.set_max_cll(800);
    creator.set_max_fall(400);
    creator.create(&program.handle, ())
}

#[test]
fn a_program_says_what_the_colours_of_its_picture_mean() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 10, 10);
    let coloured =
        program
            .global::<WpColorManagerV1>()
            .get_surface(&pane.surface, &program.handle, ());

    coloured.set_image_description(&film(&program), RenderIntent::Perceptual);
    desk.talk(&mut program);

    assert_eq!(desk.shell.placed()[0].colours, Described::SRGB);

    pane.surface.commit();
    desk.talk(&mut program);

    assert_eq!(
        desk.shell.placed()[0].colours,
        Described {
            primaries: Primaries::BT2020,
            signal: Signal::Pq,
            nits: Signal::Pq.usual_nits(),
            brightest: Some(800.0),
            target: None,
        }
    );
    assert_eq!(program.heard.coloured.ready.len(), 1);

    coloured.destroy();
    pane.surface.commit();
    desk.talk(&mut program);

    assert_eq!(desk.shell.placed()[0].colours, Described::SRGB);
}

#[test]
fn a_light_of_nothing_says_nothing_of_the_light_in_every_version() {
    for version in [1, 2] {
        let mut desk = Desk::new();

        let mut program = desk.enter();

        let pane = program.opened(&mut desk, 10, 10);
        let colours: WpColorManagerV1 = program.older(version);

        let coloured = colours.get_surface(&pane.surface, &program.handle, ());

        let unsaid = |mastered_at: Option<u32>| {
            let creator = colours.create_parametric_creator(&program.handle, ());

            creator.set_tf_named(TransferFunction::St2084Pq);
            creator.set_primaries_named(Named::Bt2020);
            creator.set_max_cll(0);
            creator.set_max_fall(0);

            if let Some(most) = mastered_at {
                creator.set_mastering_luminance(50, most);
            }

            creator.create(&program.handle, ())
        };
        let (measured, mastered) = (unsaid(None), unsaid(Some(4000)));

        for (described, brightest) in [(measured, None), (mastered, Some(4000.0))] {
            coloured.set_image_description(&described, RenderIntent::Perceptual);
            pane.surface.commit();
            desk.talk(&mut program);

            let shown = desk.shell.placed()[0].colours;

            assert_eq!(shown.signal, Signal::Pq, "{version}");
            assert_eq!(shown.brightest, brightest, "{version}");
        }
    }
}

#[test]
fn a_light_of_nothing_said_twice_is_said_twice() {
    type Says = fn(&WpImageDescriptionCreatorParamsV1);

    let twice: [Says; 2] = [
        |creator| {
            creator.set_max_cll(0);
            creator.set_max_cll(0);
        },
        |creator| {
            creator.set_max_fall(0);
            creator.set_max_fall(400);
        },
    ];

    for says in twice {
        let mut desk = Desk::new();

        let mut program = desk.enter();

        let creator = program
            .global::<WpColorManagerV1>()
            .create_parametric_creator(&program.handle, ());

        says(&creator);

        assert!(!desk.is_heard_by(&mut program));
        assert_eq!(
            program.fault(),
            Some((
                WpImageDescriptionCreatorParamsV1::interface()
                    .name
                    .to_owned(),
                1
            ))
        );
    }
}

#[test]
fn a_windows_game_says_its_colours_in_one_go() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 10, 10);
    let colours: WpColorManagerV1 = program.global();

    let coloured = colours.get_surface(&pane.surface, &program.handle, ());

    coloured.set_image_description(
        &colours.create_windows_scrgb(&program.handle, ()),
        RenderIntent::Perceptual,
    );
    pane.surface.commit();
    desk.talk(&mut program);

    let described = desk.shell.placed()[0].colours;

    assert_eq!(described.signal, Signal::Linear);
    assert_eq!((described.nits.most, described.nits.white), (80.0, 203.0));
    assert_eq!(described.brightest, None);
    assert_eq!(described.most_light(), 1000.0 / 203.0);
    assert!(desk.shell.leaves_light_unsaid());
    assert!(
        program
            .heard
            .coloured
            .features
            .contains(&Feature::WindowsBt2100)
    );
    assert!(
        !program
            .heard
            .coloured
            .curves
            .contains(&TransferFunction::Srgb)
    );
}

#[test]
fn a_program_is_told_what_its_screen_shows_and_when_that_changes() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 10, 10);
    let colours: WpColorManagerV1 = program.global();
    let screen = colours.get_output(&program.global(), &program.handle, ());

    let feedback = colours.get_surface_feedback(&pane.surface, &program.handle, ());

    let described = screen.get_image_description(&program.handle, ());

    described.get_information(&program.handle, ());
    desk.talk(&mut program);

    assert_eq!(program.heard.coloured.named, [Named::Srgb]);
    assert_eq!(program.heard.coloured.curved, [TransferFunction::Gamma22]);
    assert_eq!(program.heard.coloured.luminances, [(2000, 80, 80)]);

    let bright = Panel::hdr(Primaries::DISPLAY_P3, 250.0, 0.05, 600.0).described();

    desk.shell.shows_colours("DP-1", bright);
    desk.shell.shows_colours("DP-1", bright);
    desk.talk(&mut program);

    assert_eq!(program.heard.coloured.changed, 1);
    assert_eq!(program.heard.coloured.preferred.len(), 1);

    feedback
        .get_preferred(&program.handle, ())
        .get_information(&program.handle, ());
    desk.talk(&mut program);

    let heard = &program.heard.coloured;

    assert_eq!(heard.ready.last(), heard.preferred.last());
    assert_eq!(heard.named.last(), Some(&Named::Bt2020));
    assert_eq!(heard.curved.last(), Some(&TransferFunction::St2084Pq));
    assert_eq!(heard.luminances.last(), Some(&(500, 10_000, 250)));
    assert_eq!(heard.target.last(), Some(&(680_000, 320_000)));
    assert_eq!(heard.brightest.last(), Some(&600));
    assert_eq!(heard.done, 2);
}

#[test]
fn corners_no_screen_could_have_make_no_description() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let creator = program
        .global::<WpColorManagerV1>()
        .create_parametric_creator(&program.handle, ());

    creator.set_tf_power(22_000);
    creator.set_primaries(1, 1, 1, 1, 1, 1, 1, 1);
    creator.create(&program.handle, ());
    desk.talk(&mut program);

    assert_eq!(program.heard.coloured.failed, 1);
    assert!(program.heard.coloured.ready.is_empty());
}

#[test]
fn what_is_said_of_colours_has_to_make_sense() {
    type Says = fn(&WpImageDescriptionCreatorParamsV1, &Program);

    let faults: [(u32, Says); 6] = [
        (0, |creator, program| {
            creator.create(&program.handle, ());
        }),
        (1, |creator, _| {
            creator.set_tf_named(TransferFunction::Hlg);
            creator.set_tf_power(22_000);
        }),
        (3, |creator, _| creator.set_tf_power(9_999)),
        (3, |creator, _| creator.set_tf_named(TransferFunction::Srgb)),
        (4, |creator, _| {
            creator.set_primaries_named(Named::Cie1931Xyz);
        }),
        (5, |creator, _| creator.set_luminances(10_000, 1, 200)),
    ];

    for (code, says) in faults {
        let mut desk = Desk::new();

        let mut program = desk.enter();

        let creator = program
            .global::<WpColorManagerV1>()
            .create_parametric_creator(&program.handle, ());

        says(&creator, &program);

        assert!(!desk.is_heard_by(&mut program));
        assert_eq!(
            program.fault(),
            Some((
                WpImageDescriptionCreatorParamsV1::interface()
                    .name
                    .to_owned(),
                code
            ))
        );
    }
}

#[test]
fn a_picture_is_shown_as_it_is_only_where_its_colours_are_the_screens_own() {
    let screen = Panel::hdr(Primaries::DISPLAY_P3, 203.0, 0.0, 600.0).described();
    let film = Described {
        primaries: Primaries::BT2020,
        signal: Signal::Pq,
        nits: Signal::Pq.usual_nits(),
        brightest: Some(1000.0),
        target: None,
    };
    let brighter = Described {
        nits: Nits {
            white: 250.0,
            ..film.nits
        },
        ..film
    };

    assert!(film.is_written_like(&screen));
    assert!(!brighter.is_written_like(&screen));
    assert!(!Described::SRGB.is_written_like(&screen));
}

#[test]
fn a_picture_that_says_nothing_or_srgb_is_for_a_reference_display_and_two_pieces_are_named() {
    let of_a_plain_screen = Panel::SRGB.described();
    let ways = [
        (1, TransferFunction::Srgb, Signal::REFERENCE),
        (1, TransferFunction::Gamma22, Signal::REFERENCE),
        (1, TransferFunction::ExtSrgb, Signal::Srgb),
        (2, TransferFunction::Gamma22, Signal::REFERENCE),
        (2, TransferFunction::CompoundPower24, Signal::Srgb),
    ];

    for (version, named, signal) in ways {
        let mut desk = Desk::new();

        let mut program = desk.enter();

        let pane = program.opened(&mut desk, 10, 10);
        let colours: WpColorManagerV1 = program.older(version);

        let coloured = colours.get_surface(&pane.surface, &program.handle, ());
        let creator = colours.create_parametric_creator(&program.handle, ());

        assert!(
            desk.shell.placed()[0]
                .colours
                .is_written_like(&of_a_plain_screen)
        );

        creator.set_tf_named(named);
        creator.set_primaries_named(Named::Srgb);
        coloured.set_image_description(
            &creator.create(&program.handle, ()),
            RenderIntent::Perceptual,
        );
        pane.surface.commit();
        desk.talk(&mut program);

        let shown = desk.shell.placed()[0].colours;

        assert_eq!(shown.signal, signal, "{named:?} in {version}");
        assert_eq!(
            shown.is_written_like(&of_a_plain_screen),
            signal == Signal::REFERENCE,
            "{named:?} in {version}"
        );
    }
}

#[test]
fn a_screen_with_the_curve_in_two_pieces_is_told_by_a_name_that_means_it() {
    for (version, named) in [
        (1, TransferFunction::ExtSrgb),
        (2, TransferFunction::CompoundPower24),
    ] {
        let mut desk = Desk::new();

        let mut program = desk.enter();

        let colours: WpColorManagerV1 = program.older(version);
        let screen = colours.get_output(&program.global(), &program.handle, ());

        desk.shell.shows_colours(
            "DP-1",
            Described {
                signal: Signal::Srgb,
                ..Described::SRGB
            },
        );
        screen
            .get_image_description(&program.handle, ())
            .get_information(&program.handle, ());
        desk.talk(&mut program);

        assert_eq!(program.heard.coloured.curved, [named], "{version}");
    }
}

fn fixed_bytes(value: f64) -> [u8; 4] {
    ((value * 65_536.0).round() as i32).to_be_bytes()
}

fn xyz_tag(values: [f64; 3]) -> Vec<u8> {
    [&b"XYZ \0\0\0\0"[..], &values.map(fixed_bytes).concat()].concat()
}

fn para_tag(kind: u16, values: &[f64]) -> Vec<u8> {
    let numbers: Vec<u8> = values.iter().copied().flat_map(fixed_bytes).collect();

    [&b"para\0\0\0\0"[..], &kind.to_be_bytes(), &[0, 0], &numbers].concat()
}

fn table_curv(count: usize, light: impl Fn(f64) -> f64) -> Vec<u8> {
    let values: Vec<u8> = (0..count)
        .flat_map(|step| {
            let signal = step as f64 / (count - 1) as f64;
            let value = (light(signal).clamp(0.0, 1.0) * 65_535.0).round() as u16;

            value.to_be_bytes()
        })
        .collect();

    [&b"curv\0\0\0\0"[..], &(count as u32).to_be_bytes(), &values].concat()
}

fn build_icc(major: u8, class: &[u8; 4], space: &[u8; 4], tags: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut header = vec![0; 128];

    header[8] = major;
    header[12..16].copy_from_slice(class);
    header[16..20].copy_from_slice(space);
    header[20..24].copy_from_slice(b"XYZ ");
    header[36..40].copy_from_slice(b"acsp");

    let mut table = (tags.len() as u32).to_be_bytes().to_vec();
    let mut data = Vec::new();
    let data_at = 128 + 4 + tags.len() * 12;

    for (name, value) in tags {
        table.extend(*name);
        table.extend(((data_at + data.len()) as u32).to_be_bytes());
        table.extend((value.len() as u32).to_be_bytes());
        data.extend(value);
    }

    let mut whole = [header, table, data].concat();

    let length = whole.len() as u32;

    whole[0..4].copy_from_slice(&length.to_be_bytes());
    whole
}

fn display_p3_profile(curve: Vec<u8>) -> Vec<u8> {
    const D65: [f64; 3] = [0.950_455_9, 1.0, 1.089_057_8];

    build_icc(
        2,
        b"mntr",
        b"RGB ",
        &[
            (b"rXYZ", xyz_tag([0.515_12, 0.241_20, -0.001_05])),
            (b"gXYZ", xyz_tag([0.291_98, 0.692_25, 0.041_89])),
            (b"bXYZ", xyz_tag([0.157_10, 0.066_57, 0.784_07])),
            (b"rTRC", curve.clone()),
            (b"gTRC", curve.clone()),
            (b"bTRC", curve),
            (b"wtpt", xyz_tag(D65)),
        ],
    )
}

fn profile_file(bytes: &[u8]) -> File {
    let mut file = File::from(memfd_create("icc", MemfdFlags::CLOEXEC).unwrap());

    file.write_all(bytes).unwrap();
    file
}

fn srgb_para_tag() -> Vec<u8> {
    para_tag(3, &[2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.040_45])
}

#[test]
fn a_program_sets_colours_from_an_icc_profile() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 10, 10);
    let colours: WpColorManagerV1 = program.global();

    let surface = colours.get_surface(&pane.surface, &program.handle, ());

    let p3 = display_p3_profile(srgb_para_tag());
    let padded = [&[0u8; 32][..], &p3, &[0u8; 16][..]].concat();
    let file = profile_file(&padded);

    let creator = colours.create_icc_creator(&program.handle, ());

    creator.set_icc_file(file.as_fd(), 32, p3.len() as u32);

    let described = creator.create(&program.handle, ());

    desk.talk(&mut program);

    assert!(program.heard.coloured.features.contains(&Feature::IccV2V4));
    assert_eq!(program.heard.coloured.ready.len(), 1);
    assert_eq!(program.heard.coloured.failed, 0);

    surface.set_image_description(&described, RenderIntent::Perceptual);
    pane.surface.commit();
    desk.talk(&mut program);

    let placed = desk.shell.placed()[0].colours;

    assert!(placed.primaries.are_near(&Primaries::DISPLAY_P3));
    assert_eq!(placed.signal, Signal::Srgb);
    assert_eq!(placed.nits, Signal::Srgb.usual_nits());

    let odd_para = display_p3_profile(para_tag(4, &[2.4, 0.94, 0.05, 0.1, 0.08, 0.02, 0.01]));
    let file = profile_file(&odd_para);
    let creator = colours.create_icc_creator(&program.handle, ());

    creator.set_icc_file(file.as_fd(), 0, odd_para.len() as u32);

    let odd = creator.create(&program.handle, ());

    desk.talk(&mut program);

    surface.set_image_description(&odd, RenderIntent::Relative);
    pane.surface.commit();
    desk.talk(&mut program);

    assert!(matches!(
        desk.shell.placed()[0].colours.signal,
        Signal::Parametric(_)
    ));

    let sampled = display_p3_profile(table_curv(128, |x| 3.0 * x * x - 2.0 * x * x * x));
    let file = profile_file(&sampled);
    let creator = colours.create_icc_creator(&program.handle, ());

    creator.set_icc_file(file.as_fd(), 0, sampled.len() as u32);

    let tabled = creator.create(&program.handle, ());

    desk.talk(&mut program);

    surface.set_image_description(&tabled, RenderIntent::Perceptual);
    pane.surface.commit();
    desk.talk(&mut program);

    assert!(matches!(
        desk.shell.placed()[0].colours.signal,
        Signal::Table(_)
    ));

    described.get_information(&program.handle, ());

    assert!(!desk.is_heard_by(&mut program));
    assert_eq!(
        program.fault(),
        Some((WpImageDescriptionV1::interface().name.to_owned(), 1))
    );
}

#[test]
fn every_protocol_fault_of_the_icc_creator_is_caught_and_a_pipe_never_holds_the_compositor() {
    type Fault = fn(&WpImageDescriptionCreatorIccV1, &Program);

    let faults: [(u32, Fault); 8] = [
        (0, |creator, program| {
            creator.create(&program.handle, ());
        }),
        (1, |creator, _| {
            let bytes = display_p3_profile(srgb_para_tag());
            let file = profile_file(&bytes);

            creator.set_icc_file(file.as_fd(), 0, bytes.len() as u32);
            creator.set_icc_file(file.as_fd(), 0, bytes.len() as u32);
        }),
        (2, |creator, _| {
            let (read_end, _write_end) = pipe().unwrap();

            creator.set_icc_file(read_end.as_fd(), 0, 128);
        }),
        (2, |creator, _| {
            let file = profile_file(&[0; 256]);
            let write_only = open(
                format!("/proc/self/fd/{}", file.as_raw_fd()),
                OFlags::WRONLY | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .unwrap();

            creator.set_icc_file(write_only.as_fd(), 0, 128);
        }),
        (3, |creator, _| {
            let file = profile_file(&[0; 256]);

            creator.set_icc_file(file.as_fd(), 0, 0);
        }),
        (3, |creator, _| {
            let file = profile_file(&[0; 256]);

            creator.set_icc_file(file.as_fd(), 0, 32 * 1024 * 1024 + 1);
        }),
        (4, |creator, _| {
            let file = profile_file(&[0; 256]);

            creator.set_icc_file(file.as_fd(), 128, 129);
        }),
        (4, |creator, _| {
            let file = profile_file(&[0; 256]);

            creator.set_icc_file(file.as_fd(), u32::MAX, 100);
        }),
    ];

    for (code, fault) in faults {
        let mut desk = Desk::new();

        let mut program = desk.enter();

        let creator = program
            .global::<WpColorManagerV1>()
            .create_icc_creator(&program.handle, ());

        fault(&creator, &program);

        assert!(!desk.is_heard_by(&mut program));
        assert_eq!(
            program.fault(),
            Some((
                WpImageDescriptionCreatorIccV1::interface().name.to_owned(),
                code
            ))
        );
    }
}

#[test]
fn unsupported_or_cut_short_icc_profiles_fail_gracefully_and_cannot_be_used() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 10, 10);
    let colours: WpColorManagerV1 = program.global();

    let surface = colours.get_surface(&pane.surface, &program.handle, ());

    let table_only = build_icc(4, b"mntr", b"RGB ", &[(b"A2B0", vec![0; 64])]);
    let wrong_version = {
        let mut bytes = display_p3_profile(srgb_para_tag());

        bytes[8] = 3;
        bytes
    };
    let wrong_class = {
        let mut bytes = display_p3_profile(srgb_para_tag());

        bytes[12..16].copy_from_slice(b"prtr");
        bytes
    };
    let cmyk = build_icc(4, b"mntr", b"CMYK", &[]);
    let step = display_p3_profile(table_curv(64, |x| if x < 0.5 { 0.0 } else { 1.0 }));
    let junk = vec![0x42; 256];

    let mut last_failed = None;

    for bad in [table_only, wrong_version, wrong_class, cmyk, step, junk] {
        let file = profile_file(&bad);
        let creator = colours.create_icc_creator(&program.handle, ());

        creator.set_icc_file(file.as_fd(), 0, bad.len() as u32);
        last_failed = Some(creator.create(&program.handle, ()));
        desk.talk(&mut program);
    }

    assert_eq!(program.heard.coloured.ready.len(), 0);
    assert_eq!(program.heard.coloured.causes, [Cause::Unsupported; 6]);

    let bytes = display_p3_profile(table_curv(128, |x| Transfer::Srgb.decoded(x)));
    let file = profile_file(&bytes);
    let creator = colours.create_icc_creator(&program.handle, ());

    creator.set_icc_file(file.as_fd(), 0, bytes.len() as u32);
    desk.talk(&mut program);

    file.set_len(0).unwrap();

    let cut_short = creator.create(&program.handle, ());

    desk.talk(&mut program);

    assert_eq!(
        program.heard.coloured.causes.last(),
        Some(&Cause::OperatingSystem)
    );

    cut_short.get_information(&program.handle, ());

    assert!(!desk.is_heard_by(&mut program));
    assert_eq!(
        program.fault(),
        Some((WpImageDescriptionV1::interface().name.to_owned(), 0))
    );

    let mut program2 = desk.enter();

    let pane2 = program2.opened(&mut desk, 10, 10);
    let colours2: WpColorManagerV1 = program2.global();

    let surface2 = colours2.get_surface(&pane2.surface, &program2.handle, ());
    let file2 = profile_file(&[0; 256]);
    let creator2 = colours2.create_icc_creator(&program2.handle, ());

    creator2.set_icc_file(file2.as_fd(), 0, 256);

    let failed2 = creator2.create(&program2.handle, ());

    desk.talk(&mut program2);

    let _ = last_failed;
    let _ = surface;

    surface2.set_image_description(&failed2, RenderIntent::Perceptual);

    assert!(!desk.is_heard_by(&mut program2));
    assert_eq!(
        program2.fault(),
        Some((WpColorManagementSurfaceV1::interface().name.to_owned(), 1))
    );
}

#[derive(Default)]
struct Held {
    shut: HashSet<u64>,
    breaking: HashSet<u64>,
    entered: Vec<u64>,
}

#[derive(Default)]
struct Gate {
    held: Mutex<Held>,
    moved: Condvar,
}

impl Gate {
    fn over(desk: &mut Desk, starts: Starts) -> Arc<Self> {
        let gate = Arc::new(Self::default());

        let inside = Arc::clone(&gate);

        desk.holds_reads = true;
        desk.shell.reads_profiles_with(
            Arc::new(move |icc| {
                let file = fstat(&icc.file).unwrap().st_ino;
                let mut held = inside.held.lock();

                held.entered.push(file);
                inside.moved.notify_all();

                while held.shut.contains(&file) {
                    inside.moved.wait(&mut held);
                }

                let is_breaking = held.breaking.contains(&file);

                drop(held);

                assert!(!is_breaking, "this reader is made to break");
                read_icc_file(icc)
            }),
            starts,
        );
        gate
    }

    fn shut(&self, file: &File) {
        self.held.lock().shut.insert(inode(file));
    }

    fn open(&self, file: &File) {
        self.held.lock().shut.remove(&inode(file));
        self.moved.notify_all();
    }

    fn breaks_on(&self, file: &File) {
        self.held.lock().breaking.insert(inode(file));
    }

    fn entered(&self, count: usize) -> Vec<u64> {
        let mut held = self.held.lock();

        while held.entered.len() < count {
            let waited = self.moved.wait_for(&mut held, Duration::from_secs(10));

            assert!(!waited.timed_out(), "only {} were read", held.entered.len());
        }

        held.entered.clone()
    }
}

fn inode(file: &File) -> u64 {
    fstat(file).unwrap().st_ino
}

fn times_open(file: &File) -> usize {
    let wanted = file.metadata().unwrap();

    fs::read_dir("/proc/self/fd")
        .unwrap()
        .filter_map(|entry| fs::metadata(entry.ok()?.path()).ok())
        .filter(|open| (open.dev(), open.ino()) == (wanted.dev(), wanted.ino()))
        .count()
}

fn good_profile() -> (File, u32) {
    let bytes = display_p3_profile(srgb_para_tag());

    (profile_file(&bytes), bytes.len() as u32)
}

fn asks(program: &Program, (file, length): &(File, u32)) -> WpImageDescriptionV1 {
    let creator = program
        .global::<WpColorManagerV1>()
        .create_icc_creator(&program.handle, ());

    creator.set_icc_file(file.as_fd(), 0, *length);
    creator.create(&program.handle, ())
}

fn until(desk: &mut Desk, program: &mut Program, is_so: impl Fn(&Coloured) -> bool) {
    for _ in 0..1000 {
        desk.talk(program);

        if is_so(&program.heard.coloured) {
            return;
        }

        if let Some(ready) = desk.shell.profiles_ready() {
            let mut polled = [PollFd::new(&ready, PollFlags::IN)];
            let limit = Timespec {
                tv_sec: 1,
                tv_nsec: 0,
            };

            let _ = poll(&mut polled, Some(&limit));
        }
    }

    panic!("it never came to that: {:?}", program.heard.coloured);
}

fn ids(described: &[WpImageDescriptionV1]) -> Vec<ObjectId> {
    described.iter().map(Proxy::id).collect()
}

#[test]
fn many_profiles_of_one_program_wait_their_turn_and_are_answered_in_order() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let files: Vec<_> = (0..20).map(|_| good_profile()).collect();
    let described: Vec<_> = files.iter().map(|file| asks(&program, file)).collect();

    desk.talk(&mut program);

    assert_eq!(program.heard.coloured.answered, ids(&described));
    assert_eq!(program.heard.coloured.failed, 0);
}

#[test]
fn a_file_that_hangs_holds_up_only_the_program_that_brought_it() {
    let mut desk = Desk::new();

    let gate = Gate::over(&mut desk, Box::new(start_a_thread));

    let mut stuck = desk.enter();
    let mut other = desk.enter();

    let hanging = good_profile();
    let later = [good_profile(), good_profile()];
    let free = good_profile();

    gate.shut(&hanging.0);

    let waiting: Vec<_> = [&hanging, &later[0], &later[1]]
        .map(|file| asks(&stuck, file))
        .into();

    desk.talk(&mut stuck);

    let described = asks(&other, &free);

    until(&mut desk, &mut other, |heard| !heard.ready.is_empty());
    desk.talk(&mut stuck);

    assert_eq!(other.heard.coloured.answered, ids(&[described]));
    assert!(stuck.heard.coloured.answered.is_empty());
    assert_eq!(desk.shell.profiles_read_and_waiting(), (1, 2));
    assert_eq!(gate.entered(2).len(), 2);

    gate.open(&hanging.0);
    until(&mut desk, &mut stuck, |heard| heard.ready.len() == 3);

    assert_eq!(stuck.heard.coloured.answered, ids(&waiting));
    assert_eq!(
        gate.entered(4)[2..],
        [inode(&later[0].0), inode(&later[1].0)]
    );
    assert!(desk.shell.profiles_ready().is_none());
}

#[test]
fn only_what_is_past_the_most_that_may_wait_is_refused() {
    let mut desk = Desk::new();

    let gate = Gate::over(&mut desk, Box::new(start_a_thread));

    let mut program = desk.enter();

    let hanging = good_profile();
    let waits = good_profile();

    gate.shut(&hanging.0);

    let mut taken = vec![asks(&program, &hanging)];

    for _ in 0..MOST_PROFILES_WAITING_OF_A_CLIENT {
        taken.push(asks(&program, &waits));
        desk.talk(&mut program);
    }

    assert_eq!(program.heard.coloured.failed, 0);

    let past = asks(&program, &waits);

    desk.talk(&mut program);

    assert_eq!(program.heard.coloured.refused, ids(&[past]));
    assert_eq!(program.heard.coloured.causes, [Cause::OperatingSystem]);

    gate.open(&hanging.0);
    until(&mut desk, &mut program, |heard| {
        heard.ready.len() == taken.len()
    });

    assert_eq!(program.heard.coloured.answered, ids(&taken));
    assert_eq!(program.heard.coloured.failed, 1);
}

#[test]
fn what_is_destroyed_or_left_behind_waits_no_more_and_its_file_is_closed() {
    let mut desk = Desk::new();

    let gate = Gate::over(&mut desk, Box::new(start_a_thread));

    let mut staying = desk.enter();
    let mut leaving = desk.enter();

    let [hanging, dropped, kept] = [good_profile(), good_profile(), good_profile()];
    let [stuck, left, also_left] = [good_profile(), good_profile(), good_profile()];

    gate.shut(&hanging.0);
    gate.shut(&stuck.0);

    let read = asks(&staying, &hanging);
    let unwanted = asks(&staying, &dropped);
    let wanted = asks(&staying, &kept);

    desk.talk(&mut staying);

    for file in [&stuck, &left, &also_left] {
        asks(&leaving, file);
    }

    desk.talk(&mut leaving);

    assert_eq!(desk.shell.profiles_read_and_waiting(), (2, 4));

    for (file, _) in [&dropped, &left, &also_left] {
        assert_eq!(times_open(file), 2);
    }

    unwanted.destroy();
    desk.talk(&mut staying);

    assert_eq!(desk.shell.profiles_read_and_waiting(), (2, 3));
    assert_eq!(times_open(&dropped.0), 1);

    drop(leaving);
    desk.talk(&mut staying);

    assert_eq!(desk.shell.profiles_read_and_waiting(), (2, 1));
    assert_eq!(times_open(&left.0), 1);
    assert_eq!(times_open(&also_left.0), 1);

    read.destroy();
    desk.talk(&mut staying);
    gate.open(&hanging.0);
    until(&mut desk, &mut staying, |heard| !heard.ready.is_empty());

    assert_eq!(staying.heard.coloured.answered, ids(&[wanted]));
    assert_eq!(staying.heard.coloured.failed, 0);
    assert!(!gate.entered(3).contains(&inode(&dropped.0)));
}

#[test]
fn no_more_threads_read_than_the_limit_and_programs_past_it_wait_in_the_order_they_came() {
    let mut desk = Desk::new();

    let gate = Gate::over(&mut desk, Box::new(start_a_thread));

    let files: Vec<_> = (0..MOST_THREADS_READING).map(|_| good_profile()).collect();

    let mut programs: Vec<_> = files
        .iter()
        .map(|file| {
            gate.shut(&file.0);

            let mut program = desk.enter();

            asks(&program, file);
            desk.talk(&mut program);
            program
        })
        .collect();

    let again = good_profile();
    let next = good_profile();

    let mut first = programs.remove(0);
    let mut second = desk.enter();

    gate.shut(&next.0);
    asks(&first, &again);
    desk.talk(&mut first);

    let described = asks(&second, &next);

    desk.talk(&mut second);

    assert_eq!(
        gate.entered(MOST_THREADS_READING).len(),
        MOST_THREADS_READING
    );
    assert_eq!(
        desk.shell.profiles_read_and_waiting(),
        (MOST_THREADS_READING, 2)
    );

    drop(programs.remove(0));
    desk.talk(&mut first);

    assert_eq!(
        desk.shell.profiles_read_and_waiting(),
        (MOST_THREADS_READING, 2)
    );

    gate.open(&files[0].0);
    until(&mut desk, &mut first, |heard| !heard.ready.is_empty());

    assert_eq!(
        gate.entered(MOST_THREADS_READING + 1).last(),
        Some(&inode(&next.0))
    );
    assert_eq!(
        desk.shell.profiles_read_and_waiting(),
        (MOST_THREADS_READING, 1)
    );

    gate.open(&next.0);
    until(&mut desk, &mut second, |heard| !heard.ready.is_empty());
    until(&mut desk, &mut first, |heard| heard.ready.len() == 2);

    assert_eq!(second.heard.coloured.answered, ids(&[described]));
    assert_eq!(
        gate.entered(MOST_THREADS_READING + 2).last(),
        Some(&inode(&again.0))
    );
}

#[test]
fn a_thread_that_cannot_start_or_breaks_fails_one_profile_and_the_next_has_its_turn() {
    let mut desk = Desk::new();

    let started = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&started);
    let gate = Gate::over(
        &mut desk,
        Box::new(move |work| {
            if counted.fetch_add(1, Ordering::Relaxed) == 1 {
                return Err(io::ErrorKind::WouldBlock.into());
            }

            start_a_thread(work)
        }),
    );

    let mut program = desk.enter();

    let [hanging, unstarted, broken, fine] = [
        good_profile(),
        good_profile(),
        good_profile(),
        good_profile(),
    ];

    gate.shut(&hanging.0);
    gate.breaks_on(&broken.0);

    let described = [&hanging, &unstarted, &broken, &fine].map(|file| asks(&program, file));

    desk.talk(&mut program);
    gate.open(&hanging.0);
    until(&mut desk, &mut program, |heard| heard.ready.len() == 2);

    let heard = &program.heard.coloured;

    assert_eq!(heard.answered, [described[0].id(), described[3].id()]);
    assert_eq!(heard.refused, [described[1].id(), described[2].id()]);
    assert_eq!(heard.causes, [Cause::OperatingSystem; 2]);
    assert!(desk.shell.profiles_ready().is_none());
}
