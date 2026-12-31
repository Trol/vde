use std::time::Duration;

use vde_color::{Alpha, Range, Stored};
use vde_core::{DeviceNumber, DmaBuf, Layout};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::wp::{
    color_representation::v1::client::{
        wp_color_representation_manager_v1::{self, WpColorRepresentationManagerV1},
        wp_color_representation_surface_v1::{
            AlphaMode, Coefficients, Range as Ranged, WpColorRepresentationSurfaceV1,
        },
    },
    linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::Flags,
};

use super::{Desk, Gpu, Heard, Pane, Program, Stale};

#[derive(Debug, PartialEq, Eq)]
pub enum Offered {
    Alpha(AlphaMode),
    Coefficients(Coefficients, Ranged),
    Done,
}

impl Dispatch<WpColorRepresentationManagerV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &WpColorRepresentationManagerV1,
        event: wp_color_representation_manager_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        heard.representable.push(match event {
            wp_color_representation_manager_v1::Event::SupportedAlphaMode {
                alpha_mode: WEnum::Value(mode),
            } => Offered::Alpha(mode),

            wp_color_representation_manager_v1::Event::SupportedCoefficientsAndRanges {
                coefficients: WEnum::Value(coefficients),
                range: WEnum::Value(range),
            } => Offered::Coefficients(coefficients, range),

            wp_color_representation_manager_v1::Event::Done => Offered::Done,
            _ => return,
        });
    }
}

delegate_noop!(Heard: WpColorRepresentationSurfaceV1);

impl Program {
    pub fn represented(&self, pane: &Pane) -> WpColorRepresentationSurfaceV1 {
        self.global::<WpColorRepresentationManagerV1>()
            .get_surface(&pane.surface, &self.handle, ())
    }
}

fn stored(desk: &Desk) -> Vec<Stored> {
    desk.shell
        .placed()
        .iter()
        .map(|placed| placed.stored)
        .collect()
}

#[test]
fn a_program_hears_what_can_be_said_of_its_pictures_and_of_films() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let _manager: WpColorRepresentationManagerV1 = program.global();

    desk.talk(&mut program);

    assert_eq!(
        program.heard.representable,
        [
            Offered::Alpha(AlphaMode::PremultipliedElectrical),
            Offered::Alpha(AlphaMode::PremultipliedOptical),
            Offered::Alpha(AlphaMode::Straight),
            Offered::Coefficients(Coefficients::Identity, Ranged::Full),
            Offered::Coefficients(Coefficients::Identity, Ranged::Limited),
            Offered::Coefficients(Coefficients::Bt601, Ranged::Full),
            Offered::Coefficients(Coefficients::Bt601, Ranged::Limited),
            Offered::Coefficients(Coefficients::Bt709, Ranged::Full),
            Offered::Coefficients(Coefficients::Bt709, Ranged::Limited),
            Offered::Coefficients(Coefficients::Bt2020, Ranged::Full),
            Offered::Coefficients(Coefficients::Bt2020, Ranged::Limited),
            Offered::Done,
        ]
    );
}

#[test]
fn what_is_said_of_a_picture_holds_from_the_commit_and_goes_with_what_said_it() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 200, 100);
    let said = program.represented(&pane);
    let written = Stored {
        alpha: Alpha::Straight,
        range: Range::Limited,
        yuv: None,
    };

    said.set_alpha_mode(AlphaMode::Straight);
    said.set_coefficients_and_range(Coefficients::Identity, Ranged::Limited);
    desk.talk(&mut program);
    desk.shell.was_stale(Duration::ZERO);

    assert_eq!(stored(&desk), [Stored::AS_USUAL]);

    pane.surface.commit();
    desk.talk(&mut program);

    assert_eq!(stored(&desk), [written]);
    assert_eq!(desk.shell.was_stale(Duration::ZERO), Stale::Everywhere);

    said.destroy();
    pane.surface.commit();
    desk.talk(&mut program);

    assert_eq!(stored(&desk), [Stored::AS_USUAL]);

    program.represented(&pane);
    desk.talk(&mut program);
}

#[test]
fn what_is_said_over_several_commits_adds_up() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 200, 100);
    let said = program.represented(&pane);

    said.set_alpha_mode(AlphaMode::Straight);
    pane.surface.commit();
    said.set_coefficients_and_range(Coefficients::Identity, Ranged::Limited);
    pane.surface.commit();
    desk.talk(&mut program);

    assert_eq!(
        stored(&desk),
        [Stored {
            alpha: Alpha::Straight,
            range: Range::Limited,
            yuv: None,
        }]
    );
}

#[test]
fn a_program_that_says_what_was_not_offered_is_cut_off() {
    type Breaks = fn(&Program, &Pane, &WpColorRepresentationSurfaceV1);

    let cases: [(Breaks, &str, u32); 3] = [
        (
            |program, pane, _| {
                program.represented(pane);
            },
            "wp_color_representation_manager_v1",
            1,
        ),
        (
            |_, _, said| said.set_coefficients_and_range(Coefficients::Fcc, Ranged::Limited),
            "wp_color_representation_surface_v1",
            2,
        ),
        (
            |_, pane, said| {
                pane.surface.destroy();
                said.set_alpha_mode(AlphaMode::Straight);
            },
            "wp_color_representation_surface_v1",
            4,
        ),
    ];

    for (breaks, interface, code) in cases {
        let mut desk = Desk::new();

        let mut program = desk.enter();

        let pane = program.opened(&mut desk, 200, 100);
        let said = program.represented(&pane);

        breaks(&program, &pane, &said);

        assert!(!desk.is_heard_by(&mut program));
        assert_eq!(program.fault(), Some((interface.to_owned(), code)));
    }
}

#[test]
fn a_limited_range_of_numbers_with_a_point_is_refused_with_its_picture() {
    let mut desk = Desk::new();
    let device = DeviceNumber {
        major: 226,
        minor: 128,
    };
    let floats = Layout {
        format: DmaBuf::XBGR16161616F,
        modifier: DmaBuf::LINEAR,
        planes: 1,
    };

    desk.shell
        .draws_with(Gpu::new(device, vec![floats]).unwrap(), None);

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 8, 8);
    let said = program.represented(&pane);
    let buffer = program.params(64 * 8, 0, DmaBuf::LINEAR).create_immed(
        8,
        8,
        DmaBuf::XBGR16161616F,
        Flags::empty(),
        &program.handle,
        (),
    );

    pane.surface.attach(Some(&buffer), 0, 0);
    pane.surface.commit();
    desk.talk(&mut program);
    said.set_coefficients_and_range(Coefficients::Identity, Ranged::Limited);
    pane.surface.commit();

    assert!(!desk.is_heard_by(&mut program));
    assert_eq!(
        program.fault(),
        Some(("wp_color_representation_surface_v1".to_owned(), 3))
    );
}
