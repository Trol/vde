use vde_core::Rect;
use wayland_client::{delegate_noop, protocol::wl_compositor::WlCompositor};
use wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1,
    ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
};
use wayland_protocols_plasma::blur::client::{
    org_kde_kwin_blur::OrgKdeKwinBlur, org_kde_kwin_blur_manager::OrgKdeKwinBlurManager,
};

use super::{Desk, Heard};

delegate_noop!(Heard: ignore ExtBackgroundEffectManagerV1);
delegate_noop!(Heard: ExtBackgroundEffectSurfaceV1);
delegate_noop!(Heard: OrgKdeKwinBlurManager);
delegate_noop!(Heard: OrgKdeKwinBlur);

fn behind(desk: &Desk) -> Vec<Rect> {
    let window = desk.shell.placed()[0].surface;

    desk.shell
        .blurred_behind(window)
        .iter()
        .map(|part| part.area)
        .collect()
}

#[test]
fn what_is_behind_is_blurred_from_the_next_picture_on_until_it_is_asked_no_more() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 100, 50);
    let effect = program
        .global::<ExtBackgroundEffectManagerV1>()
        .get_background_effect(&pane.surface, &program.handle, ());
    let region = program
        .global::<WlCompositor>()
        .create_region(&program.handle, ());

    region.add(10, 0, 500, 40);
    effect.set_blur_region(Some(&region));
    region.destroy();
    desk.talk(&mut program);

    assert_eq!(behind(&desk), []);

    pane.surface.commit();
    desk.talk(&mut program);

    assert_eq!(behind(&desk), [Rect::new(10, 0, 90, 40)]);

    effect.destroy();
    pane.surface.commit();
    desk.talk(&mut program);

    assert_eq!(behind(&desk), []);
}

#[test]
fn the_older_way_of_kde_blurs_all_of_a_window_that_names_no_part() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 100, 50);
    let blurs = program.global::<OrgKdeKwinBlurManager>();

    let blur = blurs.create(&pane.surface, &program.handle, ());

    blur.set_region(None);
    blur.commit();
    pane.surface.commit();
    desk.talk(&mut program);

    assert_eq!(behind(&desk), [Rect::new(0, 0, 100, 50)]);

    blurs.unset(&pane.surface);
    pane.surface.commit();
    desk.talk(&mut program);

    assert_eq!(behind(&desk), []);
}
