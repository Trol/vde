use std::{
    fs::File,
    io::Write,
    os::fd::{AsFd, AsRawFd},
};

use rustix::{
    fs::{MemfdFlags, Mode, OFlags, memfd_create, open},
    pipe::pipe,
};
use vde_color::{Described, Display as Panel, Nits, Primaries, Signal, Transfer};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop};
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

#[derive(Debug, Default, PartialEq)]
pub struct Coloured {
    features: Vec<Feature>,
    curves: Vec<TransferFunction>,
    ready: Vec<u64>,
    failed: usize,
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
heard!(
    WpImageDescriptionV1,
    wp_image_description_v1::Event,
    heard,
    |coloured: &mut Coloured, event| match event {
        wp_image_description_v1::Event::Ready2 {
            identity_hi,
            identity_lo,
        } => coloured.ready.push(long(identity_hi, identity_lo)),
        wp_image_description_v1::Event::Failed { cause, .. } => {
            coloured.failed += 1;

            if let WEnum::Value(cause) = cause {
                coloured.causes.push(cause);
            }
        }
        _ => {}
    }
);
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
