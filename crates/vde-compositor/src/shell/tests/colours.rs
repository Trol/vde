use vde_color::{Described, Display as Panel, Nits, Primaries, Signal};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::wp::color_management::v1::client::{
    wp_color_management_output_v1::{self, WpColorManagementOutputV1},
    wp_color_management_surface_feedback_v1::{self, WpColorManagementSurfaceFeedbackV1},
    wp_color_management_surface_v1::WpColorManagementSurfaceV1,
    wp_color_manager_v1::{
        self, Feature, Primaries as Named, RenderIntent, TransferFunction, WpColorManagerV1,
    },
    wp_image_description_creator_params_v1::WpImageDescriptionCreatorParamsV1,
    wp_image_description_info_v1::{self, WpImageDescriptionInfoV1},
    wp_image_description_v1::{self, WpImageDescriptionV1},
};

use super::{Desk, Heard, Program};

#[derive(Debug, Default, PartialEq)]
pub struct Coloured {
    features: Vec<Feature>,
    curves: Vec<TransferFunction>,
    ready: Vec<u64>,
    failed: usize,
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
        wp_image_description_v1::Event::Failed { .. } => coloured.failed += 1,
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
